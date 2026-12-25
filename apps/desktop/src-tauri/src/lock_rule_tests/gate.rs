//! O portão: um servidor HTTP local no lugar da internet. Conta todos os pedidos, responde às
//! rotas registradas e **prende** as outras até o caso registrar a resposta.
//!
//! Uma rota é o método e o caminho exato, sem a parte depois do `?`. Todas as fontes cabem no
//! mesmo portão: cada uma usa caminhos próprios.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

/// Um pedido que chegou ao portão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Request {
    pub(crate) method: String,
    /// O caminho, sem a consulta.
    pub(crate) path: String,
    /// O que vem depois do `?`, como chegou (vazio: sem consulta).
    pub(crate) query: String,
    pub(crate) body: Vec<u8>,
}

impl Request {
    fn is(&self, method: &str, path: &str) -> bool {
        self.method == method && self.path == path
    }
}

/// A resposta de uma rota.
#[derive(Debug, Clone)]
pub(crate) struct Answer {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Answer {
    /// 200 com JSON.
    pub(crate) fn json(body: &serde_json::Value) -> Self {
        Self {
            status: 200,
            content_type: "application/json",
            body: body.to_string().into_bytes(),
        }
    }

    /// 200 com bytes (um jar, um instalador).
    pub(crate) fn bytes(body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            content_type: "application/octet-stream",
            body: body.into(),
        }
    }

    /// O mesmo corpo com outro código HTTP.
    pub(crate) fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

type Responder = Arc<dyn Fn(&Request) -> Answer + Send + Sync>;

#[derive(Default)]
struct State {
    answers: HashMap<(String, String), Responder>,
    /// Todos os pedidos, na ordem de chegada.
    requests: Vec<Request>,
    /// Os pedidos presos, inclusive os de quem desistiu de esperar.
    held: Vec<Request>,
}

/// O portão. Ao ser largado, fecha o servidor e as conexões presas.
pub(crate) struct NetGate {
    address: String,
    state: Arc<watch::Sender<State>>,
    server: JoinHandle<()>,
}

impl NetGate {
    /// Abre o portão, com todas as rotas presas.
    pub(crate) async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(watch::Sender::new(State::default()));
        let server = tokio::spawn({
            let state = Arc::clone(&state);
            async move {
                // Dentro da tarefa: as conexões presas acabam junto com ela.
                let mut connections = JoinSet::new();
                while let Ok((socket, _)) = listener.accept().await {
                    connections.spawn(serve(socket, Arc::clone(&state)));
                }
            }
        });
        Self {
            address,
            state,
            server,
        }
    }

    /// O endereço de um caminho (que começa com `/`) no portão.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.address)
    }

    /// Responde a uma rota: solta os pedidos presos nela e responde aos próximos na hora.
    pub(crate) fn answer(&self, method: &str, path: &str, answer: Answer) {
        self.answer_with(method, path, move |_| answer.clone());
    }

    /// O mesmo, com a resposta montada a partir do pedido (consulta ou corpo).
    pub(crate) fn answer_with(
        &self,
        method: &str,
        path: &str,
        answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
    ) {
        let route = (method.to_owned(), path.to_owned());
        self.state.send_modify(|state| {
            state.answers.insert(route, Arc::new(answer));
        });
    }

    /// Volta a prender uma rota que já tinha resposta.
    pub(crate) fn hold(&self, method: &str, path: &str) {
        let route = (method.to_owned(), path.to_owned());
        self.state.send_modify(|state| {
            state.answers.remove(&route);
        });
    }

    /// Espera um pedido ficar preso nesta rota. Pedido de outra rota não vale.
    pub(crate) async fn reached(&self, method: &str, path: &str) {
        self.wait_for(|state| state.held.iter().any(|request| request.is(method, path)))
            .await;
    }

    /// Espera o primeiro pedido, de qualquer rota, preso ou respondido.
    pub(crate) async fn any_request(&self) {
        self.wait_for(|state| !state.requests.is_empty()).await;
    }

    async fn wait_for(&self, ready: impl FnMut(&State) -> bool) {
        // O portão guarda o outro lado do canal: ele não fecha durante a espera.
        self.state.subscribe().wait_for(ready).await.unwrap();
    }

    /// Todos os pedidos, na ordem de chegada.
    pub(crate) fn requests(&self) -> Vec<Request> {
        self.state.borrow().requests.clone()
    }

    /// Os pedidos em texto, para a mensagem de falha.
    pub(crate) fn summary(&self) -> String {
        let state = self.state.borrow();
        let list = |requests: &[Request]| {
            requests
                .iter()
                .map(|request| format!("{} {}", request.method, request.path))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "pedidos: [{}]; presos agora: [{}]",
            list(&state.requests),
            list(&state.held)
        )
    }
}

impl Drop for NetGate {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// Atende um pedido e fecha a conexão.
async fn serve(mut socket: TcpStream, state: Arc<watch::Sender<State>>) {
    let Some(request) = read_request(&mut socket).await else {
        return;
    };
    let route = (request.method.clone(), request.path.clone());
    state.send_modify(|state| {
        state.requests.push(request.clone());
        state.held.push(request.clone());
        // Com resposta pronta o pedido não chega a ficar preso.
        if state.answers.contains_key(&route) {
            state.held.pop();
        }
    });
    let mut changes = state.subscribe();
    let Ok(responder) = changes
        .wait_for(|state| state.answers.contains_key(&route))
        .await
        .map(|state| Arc::clone(&state.answers[&route]))
    else {
        return;
    };
    state.send_modify(|state| {
        if let Some(position) = state.held.iter().position(|held| *held == request) {
            state.held.remove(position);
        }
    });
    let answer = responder(&request);
    let head = format!(
        "HTTP/1.1 {} Resposta\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        answer.status,
        answer.content_type,
        answer.body.len()
    );
    // O cliente pode ter desistido: não é erro do portão.
    let _ = socket.write_all(head.as_bytes()).await;
    if request.method != "HEAD" {
        let _ = socket.write_all(&answer.body).await;
    }
    let _ = socket.shutdown().await;
}

/// Lê o pedido inteiro, com o corpo de `content-length` (`None`: a conexão fechou antes).
async fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let head_end = loop {
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break end;
        }
        if socket.read_buf(&mut bytes).await.ok()? == 0 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let length = lines
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(0, |(_, value)| value.trim().parse().unwrap());
    let mut body = bytes.split_off(head_end + 4);
    while body.len() < length {
        if socket.read_buf(&mut body).await.ok()? == 0 {
            return None;
        }
    }
    Some(Request {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        body,
    })
}

mod tests {
    use std::time::Duration;

    use serde_json::json;
    use warden_http::{HttpClient, HttpConfig};

    use super::*;

    /// Só para o teste não ficar preso se o portão falhar.
    const LIMIT: Duration = Duration::from_secs(30);

    /// Manda um pedido numa tarefa e devolve o código HTTP e o corpo.
    fn send(gate: &NetGate, method: &str, path: &str) -> JoinHandle<(u16, Vec<u8>)> {
        let http = HttpClient::new(HttpConfig::for_version("teste")).unwrap();
        let url = warden_http::parse_url(&gate.url(path)).unwrap();
        let request = match method {
            "GET" => http.get(url),
            "HEAD" => http.head(url),
            _ => http.post_json(url, &json!({ "ids": [1, 2] })).unwrap(),
        };
        tokio::spawn(async move {
            let response = request.send_unchecked().await.unwrap();
            let status = response.status().as_u16();
            (status, response.bytes_limited(1024).await.unwrap())
        })
    }

    async fn end(task: JoinHandle<(u16, Vec<u8>)>) -> (u16, String) {
        let (status, body) = tokio::time::timeout(LIMIT, task).await.unwrap().unwrap();
        (status, String::from_utf8(body).unwrap())
    }

    /// A rota sem resposta prende só os pedidos dela, avisa e solta quando a resposta chega.
    #[tokio::test]
    async fn prende_a_rota_ate_a_resposta_e_nao_segura_as_outras() {
        let gate = NetGate::start().await;
        gate.answer("GET", "/v2/livre", Answer::bytes("livre"));
        let held = send(&gate, "GET", "/v2/presa?ids=1");
        tokio::time::timeout(LIMIT, gate.reached("GET", "/v2/presa"))
            .await
            .unwrap();
        assert_eq!(
            end(send(&gate, "GET", "/v2/livre")).await,
            (200, "livre".into())
        );
        assert!(!held.is_finished());
        assert_eq!(
            gate.summary(),
            "pedidos: [GET /v2/presa, GET /v2/livre]; presos agora: [GET /v2/presa]"
        );
        assert_eq!(gate.requests()[0].query, "ids=1");

        gate.answer("GET", "/v2/presa", Answer::json(&json!([])));
        assert_eq!(end(held).await, (200, "[]".into()));
        assert!(gate.summary().ends_with("presos agora: []"));
    }

    /// O método faz parte da rota, a resposta pode vir do corpo e a rota pode ser presa de novo.
    #[tokio::test]
    async fn responde_pelo_corpo_e_prende_de_novo() {
        let gate = NetGate::start().await;
        gate.answer_with("POST", "/v1/mods", |request| {
            Answer::bytes(request.body.clone()).with_status(202)
        });
        assert_eq!(
            end(send(&gate, "POST", "/v1/mods")).await,
            (202, "{\"ids\":[1,2]}".into())
        );
        gate.answer("HEAD", "/v1/mods", Answer::bytes("sem corpo"));
        assert_eq!(
            end(send(&gate, "HEAD", "/v1/mods")).await,
            (200, String::new())
        );

        gate.hold("POST", "/v1/mods");
        let held = send(&gate, "POST", "/v1/mods");
        tokio::time::timeout(LIMIT, gate.reached("POST", "/v1/mods"))
            .await
            .unwrap();
        assert!(!held.is_finished());
        held.abort();
    }
}
