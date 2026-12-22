//! Decisões do workflow "Testes longos": o que já foi testado, o completo antes da versão e o Gemini.
//!
//! `cargo xtask testes-longos <codigo-novo | conferir-completo | sequencia-gemini>` (FIX-NOTURNO;
//! ADR-0075). O YAML só agenda e chama; o que decide fica aqui, com teste:
//!
//! - **`codigo-novo`** (toda noite): diz se o E2E e a conformidade no Windows precisam rodar no
//!   commit atual. Não precisam se já terminaram os testes nesse commit, passando ou falhando.
//!   Uma execução que parou antes dos testes (máquina, rede, cancelamento) não conta, mas depois
//!   de [`MAX_ATTEMPTS`] assim o commit é deixado de lado, para não repetir toda noite. Enquanto
//!   o último resultado do commit for falha, cada noite pulada avisa, com o endereço dela;
//! - **`conferir-completo`** (`release.yml`): só aceita o commit com o completo verde e diz o
//!   que falta e como disparar. Um Gemini "sem conclusão" não bloqueia, mas aparece no resumo;
//! - **`sequencia-gemini`** (toda semana): conta quantas execuções seguidas ficaram sem conclusão
//!   e falha a partir de [`MAX_INCONCLUSIVE`], para o aviso não virar rotina sem ninguém ver.
//!
//! Lê a API do GitHub pelo `gh` (na CI, com o `GH_TOKEN` só neste comando, que não compila).

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::util::{Cmd, find_program};

/// Arquivo do workflow dos testes longos.
const WORKFLOW: &str = "testes-longos.yml";
/// Passo do `comum.yml` que roda os testes; antes dele é só preparação da máquina.
const TEST_STEP: &str = "Rodar";
/// Título do aviso que o job de rede escreve quando o Google não respondeu a tempo (ADR-0074).
const INCONCLUSIVE_TITLE: &str = "Gemini sem conclusão";
/// Título do aviso das noites puladas num commit que falhou.
const FAILED_TITLE: &str = "Teste longo com falha";

const E2E: &str = "Windows · E2E";
const CONFORMANCE: &str = "Windows · conformidade";
const PERFORMANCE: &str = "Windows · desempenho (release)";
const JVM_MEMORY: &str = "Windows · memória da JVM (Java 8, 17, 21 e 25)";
const NETWORK: &str = "Linux · testes de rede";
/// O completo: todos verdes no commit da versão.
const FULL: [&str; 5] = [E2E, CONFORMANCE, PERFORMANCE, JVM_MEMORY, NETWORK];

/// Tentativas que pararam antes dos testes até o agendamento desistir do commit.
const MAX_ATTEMPTS: usize = 3;
/// Execuções seguidas sem conclusão do Gemini que fazem o `sequencia-gemini` falhar.
const MAX_INCONCLUSIVE: usize = 3;

/// Argumentos de `cargo xtask testes-longos`.
#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    question: Question,
}

#[derive(Debug, clap::Subcommand)]
enum Question {
    /// Diz quais testes o commit ainda não teve (`e2e` e `conformidade`, no `GITHUB_OUTPUT`).
    CodigoNovo {
        /// Commit a conferir (SHA completo).
        #[arg(long)]
        commit: String,
        /// A execução que está perguntando, que não conta.
        #[arg(long)]
        execucao: u64,
    },
    /// Falha se o commit não tiver o completo verde.
    ConferirCompleto {
        /// Commit da versão (SHA completo).
        #[arg(long)]
        commit: String,
    },
    /// Conta as execuções seguidas em que o Gemini ficou sem conclusão.
    SequenciaGemini {
        /// A execução atual, que é a primeira da contagem.
        #[arg(long)]
        execucao: u64,
    },
}

/// Uma execução do workflow.
#[derive(Clone, Debug, Deserialize)]
struct Run {
    id: u64,
    status: String,
    conclusion: Option<String>,
    event: String,
    head_branch: Option<String>,
    html_url: String,
}

/// Um job de uma execução (na última tentativa dela).
#[derive(Clone, Debug, Deserialize)]
struct Job {
    id: u64,
    name: String,
    status: String,
    conclusion: Option<String>,
    html_url: String,
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Clone, Debug, Deserialize)]
struct Step {
    name: String,
    conclusion: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct Annotation {
    title: Option<String>,
    message: Option<String>,
}

/// O que se lê do GitHub (simulado nos testes).
trait GitHub {
    /// Execuções do workflow dos testes longos, da mais nova para a mais antiga.
    fn runs(&self, filter: &str) -> Result<Vec<Run>>;
    fn jobs(&self, run: u64) -> Result<Vec<Job>>;
    fn annotations(&self, job: u64) -> Result<Vec<Annotation>>;
}

/// O GitHub de verdade, pelo `gh api`.
struct Api {
    repository: String,
}

impl Api {
    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let text = Cmd::new(find_program("gh")?)
            .args(["api", &format!("repos/{}/{path}", self.repository)])
            .read()?;
        serde_json::from_str(&text).with_context(|| format!("resposta inesperada do GitHub: {path}"))
    }
}

impl GitHub for Api {
    fn runs(&self, filter: &str) -> Result<Vec<Run>> {
        // Todas as páginas: num commit parado há meses, a execução que testou é a mais antiga.
        let path = format!(
            "repos/{}/actions/workflows/{WORKFLOW}/runs?{filter}&per_page=100",
            self.repository
        );
        let text = Cmd::new(find_program("gh")?)
            .args(["api", "--paginate", "--jq", ".workflow_runs[]", &path])
            .read()?;
        serde_json::Deserializer::from_str(&text)
            .into_iter()
            .collect::<Result<_, _>>()
            .with_context(|| format!("resposta inesperada do GitHub: {path}"))
    }

    fn jobs(&self, run: u64) -> Result<Vec<Job>> {
        #[derive(Deserialize)]
        struct Page {
            jobs: Vec<Job>,
        }
        let path = format!("actions/runs/{run}/jobs?per_page=100");
        Ok(self.get::<Page>(&path)?.jobs)
    }

    fn annotations(&self, job: u64) -> Result<Vec<Annotation>> {
        // O ID do job é também o do "check run", que guarda os avisos dele.
        self.get(&format!("check-runs/{job}/annotations?per_page=100"))
    }
}

pub fn run(args: &Args) -> Result<()> {
    let repository =
        std::env::var("GITHUB_REPOSITORY").unwrap_or_else(|_| "Kriticales/Warden".to_owned());
    let api = Api { repository };
    match &args.question {
        Question::CodigoNovo { commit, execucao } => {
            let runs = tests_of(&api, commit, *execucao)?;
            for (output, name) in [("e2e", E2E), ("conformidade", CONFORMANCE)] {
                let need = needs_test(name, &runs);
                report(&format!("- **{name}:** {}", need.explain()))?;
                if let Some(warning) = need.failure_warning(name) {
                    println!("::warning title={FAILED_TITLE}::{warning}");
                }
                append("GITHUB_OUTPUT", &format!("{output}={}", need == Need::Test))?;
            }
            Ok(())
        }
        Question::ConferirCompleto { commit } => {
            let full = check_full(&api, commit)?;
            report(&format!("Completo verde nesse commit: {}", full.url))?;
            if let Some(warning) = inconclusive_warning(&api, full.network_job)? {
                println!("::warning title={INCONCLUSIVE_TITLE}::{warning}");
                report(&format!("**Gemini sem conclusão no completo (não bloqueia):** {warning}"))?;
            }
            Ok(())
        }
        Question::SequenciaGemini { execucao } => {
            let streak = inconclusive_streak(&api, *execucao)?;
            report(&streak_text(streak))?;
            if streak >= MAX_INCONCLUSIVE {
                bail!("{}", streak_text(streak));
            }
            Ok(())
        }
    }
}

/// Mostra no log e no resumo da execução.
fn report(text: &str) -> Result<()> {
    println!("{text}");
    append("GITHUB_STEP_SUMMARY", text)
}

/// Acrescenta uma linha ao arquivo que a variável do GitHub aponta (fora da CI, nada).
fn append(variable: &str, line: &str) -> Result<()> {
    let Some(path) = std::env::var_os(variable) else {
        return Ok(());
    };
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// Os jobs das outras execuções nesse commit, da mais nova para a mais antiga. Lê a partir da
/// mais antiga até os dois testes aparecerem: num commit parado, quem testou foi a primeira
/// execução, e as noites puladas depois dela não precisam ser lidas. Dali em diante só as
/// disparadas à mão podem ter testado de novo, e essas são lidas, porque vale o último resultado.
fn tests_of(github: &dyn GitHub, commit: &str, current: u64) -> Result<Vec<Vec<Job>>> {
    let runs = github.runs(&format!("head_sha={commit}"))?;
    let mut found: Vec<Vec<Job>> = Vec::new();
    let mut all_tested = false;
    for run in runs.iter().rev().filter(|run| run.id != current) {
        if all_tested && run.event != "workflow_dispatch" {
            continue;
        }
        found.push(github.jobs(run.id)?);
        let tested = |name| {
            found
                .iter()
                .any(|jobs| find_job(jobs, name).is_some_and(tests_ended))
        };
        all_tested = tested(E2E) && tested(CONFORMANCE);
    }
    found.reverse();
    Ok(found)
}

/// O job pelo nome; quem chama o `comum.yml` aparece como `<nome> / rodar`.
fn find_job<'a>(jobs: &'a [Job], name: &str) -> Option<&'a Job> {
    jobs.iter().find(|job| {
        job.name
            .strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" / "))
    })
}

/// Se terminou (`success` ou `failure`), e não foi pulado nem cancelado.
fn ended(conclusion: Option<&str>) -> bool {
    matches!(conclusion, Some("success" | "failure"))
}

/// Se os testes do job chegaram ao fim: um job que quebrou na preparação não testou nada.
fn tests_ended(job: &Job) -> bool {
    ended(job.conclusion.as_deref())
        && job
            .steps
            .iter()
            .any(|step| step.name == TEST_STEP && ended(step.conclusion.as_deref()))
}

/// Se o commit precisa de um teste, e por quê.
#[derive(Debug, PartialEq, Eq)]
enum Need {
    Test,
    Tested { result: String, url: String },
    Running { url: String },
    GaveUp { url: String },
}

impl Need {
    fn explain(&self) -> String {
        match self {
            Self::Test => "roda agora (este commit ainda não teve este teste).".to_owned(),
            Self::Tested { result, url } => {
                let result = if result == "success" { "passou" } else { "falhou" };
                format!("pulado, este commit já foi testado e {result}: {url}")
            }
            Self::Running { url } => format!("pulado, já está rodando neste commit: {url}"),
            Self::GaveUp { url } => format!(
                "pulado, {MAX_ATTEMPTS} execuções neste commit pararam antes de terminar os \
                 testes; veja a última e dispare à mão: {url}"
            ),
        }
    }

    /// O aviso da noite pulada se o último resultado do commit foi falha: sem ele, as noites
    /// seguintes ficam verdes e a falha some da lista de execuções.
    fn failure_warning(&self, name: &str) -> Option<String> {
        match self {
            Self::Tested { result, url } if result != "success" => Some(format!(
                "{name} falhou neste commit e não roda de novo sozinho. A falha: {url}"
            )),
            _ => None,
        }
    }
}

/// Se o teste `name` precisa rodar (e o último resultado dele), pelos jobs das execuções anteriores nesse commit.
fn needs_test(name: &str, runs: &[Vec<Job>]) -> Need {
    let attempts: Vec<&Job> = runs
        .iter()
        .filter_map(|jobs| find_job(jobs, name))
        .filter(|job| job.conclusion.as_deref() != Some("skipped"))
        .collect();
    if let Some(job) = attempts.iter().find(|job| tests_ended(job)) {
        return Need::Tested {
            result: job.conclusion.clone().unwrap_or_default(),
            url: job.html_url.clone(),
        };
    }
    if let Some(job) = attempts.iter().find(|job| job.status != "completed") {
        return Need::Running {
            url: job.html_url.clone(),
        };
    }
    match attempts.first() {
        Some(last) if attempts.len() >= MAX_ATTEMPTS => Need::GaveUp {
            url: last.html_url.clone(),
        },
        _ => Need::Test,
    }
}

/// O completo aceito para a versão.
#[derive(Debug)]
struct Full {
    url: String,
    network_job: u64,
}

/// O completo mais novo do commit (o cancelado não conta), se estiver todo verde.
fn check_full(github: &dyn GitHub, commit: &str) -> Result<Full> {
    let how = format!(
        "Como resolver: em Actions → Testes longos → Run workflow, branch main, espere ficar \
         verde e dispare a Release de novo. O completo testa o commit mais novo do main; se ele \
         não for mais o {commit}, faça a Release desse commit mais novo."
    );
    let runs = github.runs(&format!("head_sha={commit}"))?;
    let Some(run) = runs.iter().find(|run| {
        run.event == "workflow_dispatch"
            && run.head_branch.as_deref() == Some("main")
            && run.conclusion.as_deref() != Some("cancelled")
    }) else {
        bail!("o commit {commit} não teve os testes completos. {how}");
    };
    let url = &run.html_url;
    if run.status != "completed" {
        bail!("os testes completos do commit {commit} ainda estão rodando: {url}");
    }
    let jobs = github.jobs(run.id)?;
    let mut missing = String::new();
    for name in FULL {
        let job = find_job(&jobs, name);
        let state = match job.and_then(|job| job.conclusion.as_deref()) {
            Some("success") => continue,
            Some("failure") => "falhou",
            Some("skipped") | None => "não rodou",
            Some("cancelled") => "foi cancelado ou passou do tempo",
            Some(other) => other,
        };
        let url = job.map_or(url, |job| &job.html_url);
        let _ = write!(missing, "\n- {name}: {state} ({url})");
    }
    if !missing.is_empty() {
        bail!("os testes completos do commit {commit} não estão verdes:{missing}\n{how}");
    }
    let network = find_job(&jobs, NETWORK).context("sem o job de rede")?;
    Ok(Full {
        url: url.clone(),
        network_job: network.id,
    })
}

/// O aviso "Gemini sem conclusão" do job de rede, se houver.
fn inconclusive_warning(github: &dyn GitHub, job: u64) -> Result<Option<String>> {
    let found = github
        .annotations(job)?
        .into_iter()
        .find(|note| note.title.as_deref() == Some(INCONCLUSIVE_TITLE));
    Ok(found.map(|note| note.message.unwrap_or_default()))
}

/// Quantas execuções seguidas do teste de rede no `main`, da atual para trás, ficaram sem
/// conclusão do Gemini. As que não rodaram o teste de rede não contam nem interrompem.
fn inconclusive_streak(github: &dyn GitHub, current: u64) -> Result<usize> {
    let previous = github.runs("branch=main&status=completed")?;
    let ids = std::iter::once(current).chain(
        previous
            .into_iter()
            .map(|run| run.id)
            .filter(|id| *id < current),
    );
    let mut streak = 0;
    for id in ids {
        let jobs = github.jobs(id)?;
        let Some(job) = find_job(&jobs, NETWORK).filter(|job| tests_ended(job)) else {
            continue;
        };
        if inconclusive_warning(github, job.id)?.is_none() {
            break;
        }
        streak += 1;
        if streak >= MAX_INCONCLUSIVE {
            break;
        }
    }
    Ok(streak)
}

fn streak_text(streak: usize) -> String {
    match streak {
        0 => "Gemini: o teste de rede desta execução teve conclusão.".to_owned(),
        1 => "Gemini: sem conclusão nesta execução; na anterior, teve.".to_owned(),
        MAX_INCONCLUSIVE.. => format!(
            "Gemini: {MAX_INCONCLUSIVE} execuções seguidas ou mais sem conclusão. O teste deixou \
             de medir o Gemini: veja os tempos no resumo de cada uma e a ADR-0074."
        ),
        _ => format!("Gemini: {streak} execuções seguidas sem conclusão."),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;

    use super::*;
    use crate::util::workspace_root;

    const SHA: &str = "4078e8ddbc4b47c3089bfc3c947e2c5064b04c18";

    fn run_of(id: u64, event: &str, status: &str, conclusion: Option<&str>) -> Run {
        Run {
            id,
            status: status.to_owned(),
            conclusion: conclusion.map(str::to_owned),
            event: event.to_owned(),
            head_branch: Some("main".to_owned()),
            html_url: format!("https://github.test/runs/{id}"),
        }
    }

    /// Um job que chamou o `comum.yml`; `tests` é o resultado do passo que roda os testes.
    fn job(id: u64, name: &str, conclusion: Option<&str>, tests: Option<&str>) -> Job {
        Job {
            id,
            name: format!("{name} / rodar"),
            status: if conclusion.is_some() { "completed" } else { "in_progress" }.to_owned(),
            conclusion: conclusion.map(str::to_owned),
            html_url: format!("https://github.test/jobs/{id}"),
            steps: ["Set up job", TEST_STEP]
                .map(|name| Step {
                    name: name.to_owned(),
                    conclusion: if name == TEST_STEP { tests } else { Some("success") }
                        .map(str::to_owned),
                })
                .to_vec(),
        }
    }

    fn e2e(id: u64, conclusion: Option<&str>, tests: Option<&str>) -> Vec<Job> {
        vec![job(id, E2E, conclusion, tests)]
    }

    #[test]
    fn commit_novo_roda_e_a_propria_execucao_nao_conta() {
        assert_eq!(needs_test(E2E, &[]), Need::Test);
        let github = Fake::with([(run_of(9, "schedule", "in_progress", None), e2e(9, None, None))]);
        let runs = tests_of(&github, SHA, 9).unwrap();
        assert_eq!(needs_test(E2E, &runs), Need::Test);
    }

    #[test]
    fn commit_testado_nao_repete_passando_ou_falhando() {
        for result in ["success", "failure"] {
            let runs = [e2e(1, Some(result), Some(result))];
            let need = needs_test(E2E, &runs);
            assert!(
                matches!(&need, Need::Tested { result: r, .. } if r == result),
                "{need:?}"
            );
            // O outro teste, que não rodou nessa execução, continua faltando.
            assert_eq!(needs_test(CONFORMANCE, &runs), Need::Test);
        }
    }

    #[test]
    fn noite_pulada_avisa_enquanto_o_ultimo_resultado_for_falha() {
        // Só o E2E muda de resultado; a conformidade passa sempre.
        let tested = |id, event, result| {
            let jobs = [(E2E, result), (CONFORMANCE, "success")]
                .map(|(name, result)| job(id * 10, name, Some(result), Some(result)));
            (run_of(id, event, "completed", Some(result)), jobs.to_vec())
        };
        let night = |id, result| tested(id, "schedule", result);
        let by_hand = |id, result| tested(id, "workflow_dispatch", result);
        let skipped = |id| {
            let jobs = [E2E, CONFORMANCE].map(|name| job(id * 10, name, Some("skipped"), None));
            (run_of(id, "schedule", "completed", Some("success")), jobs.to_vec())
        };
        let warning = |name, runs: Vec<(Run, Vec<Job>)>| {
            let runs = tests_of(&Fake::with(runs), SHA, 99).unwrap();
            let need = needs_test(name, &runs);
            assert!(matches!(need, Need::Tested { .. }), "rodaria de novo: {need:?}");
            need.failure_warning(name)
        };

        let failed = || vec![skipped(3), skipped(2), night(1, "failure")];
        let text = warning(E2E, failed()).unwrap();
        assert!(
            text.contains(E2E) && text.contains("https://github.test/jobs/10"),
            "{text}"
        );
        assert_eq!(warning(CONFORMANCE, failed()), None);
        assert_eq!(warning(E2E, vec![skipped(2), night(1, "success")]), None);
        // Um completo disparado à mão depois muda o último resultado, para os dois lados.
        let fixed = vec![skipped(4), by_hand(3, "success"), skipped(2), night(1, "failure")];
        assert_eq!(warning(E2E, fixed), None);
        let broke = vec![skipped(4), by_hand(3, "failure"), skipped(2), night(1, "success")];
        assert!(warning(E2E, broke).unwrap().contains("/jobs/30"));
    }

    #[test]
    fn cancelada_pulada_ou_quebrada_na_preparacao_nao_conta() {
        for (conclusion, tests) in [
            ("cancelled", Some("cancelled")),
            ("skipped", None),
            ("failure", Some("skipped")),
            ("failure", None),
        ] {
            let runs = [e2e(1, Some(conclusion), tests)];
            assert_eq!(needs_test(E2E, &runs), Need::Test, "{conclusion} {tests:?}");
        }
    }

    #[test]
    fn depois_de_tres_paradas_antes_dos_testes_o_commit_nao_repete_mais() {
        let broken = |id| e2e(id, Some("failure"), Some("skipped"));
        assert_eq!(needs_test(E2E, &[broken(2), broken(1)]), Need::Test);
        let need = needs_test(E2E, &[broken(3), broken(2), broken(1)]);
        let url = "https://github.test/jobs/3".to_owned();
        assert_eq!(need, Need::GaveUp { url });
        // Uma que terminou, em qualquer posição, vale mais que as paradas.
        let ended = e2e(1, Some("success"), Some("success"));
        let runs = [broken(4), broken(3), broken(2), ended];
        assert!(matches!(needs_test(E2E, &runs), Need::Tested { .. }));
        // As puladas (noites sem código novo) não são tentativas.
        let skipped = |id| e2e(id, Some("skipped"), None);
        assert_eq!(needs_test(E2E, &[skipped(3), skipped(2), skipped(1)]), Need::Test);
    }

    #[test]
    fn o_que_esta_rodando_no_mesmo_commit_nao_repete() {
        let runs = [e2e(1, None, None)];
        assert!(matches!(needs_test(E2E, &runs), Need::Running { .. }));
    }

    #[test]
    fn meses_sem_codigo_novo_nao_repetem_o_teste_nem_leem_cada_noite() {
        let nights = (1..=200).rev().map(|id| {
            let result = if id == 1 { "failure" } else { "skipped" };
            let tests = (id == 1).then_some("failure");
            let jobs = [E2E, CONFORMANCE].map(|name| job(id, name, Some(result), tests));
            (run_of(id, "schedule", "completed", Some("success")), jobs.to_vec())
        });
        let github = Fake::with(nights);
        let runs = tests_of(&github, SHA, 201).unwrap();
        assert_eq!(runs.len(), 1, "só a primeira execução foi lida");
        for name in [E2E, CONFORMANCE] {
            assert!(matches!(needs_test(name, &runs), Need::Tested { .. }));
        }
    }

    fn full(id: u64, change: impl Fn(&str) -> Option<&'static str>) -> (Run, Vec<Job>) {
        let jobs = FULL
            .iter()
            .zip(id * 10..)
            .map(|(name, job_id)| {
                let conclusion = change(name);
                job(job_id, name, conclusion, conclusion)
            })
            .collect();
        let run = run_of(id, "workflow_dispatch", "completed", Some("success"));
        (run, jobs)
    }

    /// A execução da noite, verde: não é o completo.
    fn night(id: u64) -> (Run, Vec<Job>) {
        let run = run_of(id, "schedule", "completed", Some("success"));
        (run, e2e(id, Some("success"), Some("success")))
    }

    fn check<const N: usize>(runs: [(Run, Vec<Job>); N]) -> Result<Full, String> {
        check_full(&Fake::with(runs), SHA).map_err(|error| error.to_string())
    }

    #[test]
    fn versao_so_com_o_completo_verde() {
        let accepted = check([night(6), full(5, |_| Some("success"))]).unwrap();
        assert_eq!(accepted.url, "https://github.test/runs/5");
        assert_eq!(accepted.network_job, 54);
    }

    #[test]
    fn sem_completo_a_mensagem_diz_como_disparar() {
        let error = check([night(6)]).unwrap_err();
        assert!(error.contains("não teve os testes completos"), "{error}");
        assert!(error.contains("Actions → Testes longos → Run workflow"), "{error}");
        // Nem o disparado de outra branch.
        let mut other = full(5, |_| Some("success"));
        other.0.head_branch = Some("fix/outra".to_owned());
        assert!(check([other]).is_err());
    }

    #[test]
    fn completo_vermelho_diz_cada_teste_que_falta() {
        let error = check([full(5, |name| match name {
            E2E => Some("failure"),
            JVM_MEMORY => Some("skipped"),
            _ => Some("success"),
        })])
        .unwrap_err();
        assert!(
            error.contains("- Windows · E2E: falhou (https://github.test/jobs/50)"),
            "{error}"
        );
        assert!(error.contains("- Windows · memória da JVM (Java 8, 17, 21 e 25): não rodou"));
        assert!(!error.contains("conformidade"), "{error}");
        assert!(error.contains("Como resolver"), "{error}");
    }

    #[test]
    fn vale_o_completo_mais_novo_menos_o_cancelado() {
        let green = || full(5, |_| Some("success"));
        let red = full(6, |name| {
            Some(if name == E2E { "failure" } else { "success" })
        });
        assert!(check([red, green()]).is_err());
        let mut cancelled = full(7, |_| Some("cancelled"));
        cancelled.0.conclusion = Some("cancelled".to_owned());
        assert!(check([cancelled, green()]).is_ok());
        let mut running = full(8, |_| None);
        running.0.status = "in_progress".to_owned();
        running.0.conclusion = None;
        let error = check([running, green()]).unwrap_err();
        assert!(error.contains("ainda estão rodando"), "{error}");
    }

    /// GitHub simulado: execuções, jobs e quais jobs têm o aviso do Gemini.
    #[derive(Default)]
    struct Fake {
        runs: Vec<Run>,
        jobs: HashMap<u64, Vec<Job>>,
        inconclusive: Vec<u64>,
    }

    impl Fake {
        /// `runs`: da mais nova para a mais antiga, como o GitHub devolve.
        fn with(runs: impl IntoIterator<Item = (Run, Vec<Job>)>) -> Self {
            let mut fake = Self::default();
            for (run, jobs) in runs {
                fake.jobs.insert(run.id, jobs);
                fake.runs.push(run);
            }
            fake
        }
    }

    impl GitHub for Fake {
        fn runs(&self, _filter: &str) -> Result<Vec<Run>> {
            Ok(self.runs.clone())
        }

        fn jobs(&self, run: u64) -> Result<Vec<Job>> {
            Ok(self.jobs.get(&run).cloned().unwrap_or_default())
        }

        fn annotations(&self, job: u64) -> Result<Vec<Annotation>> {
            let other = Annotation {
                title: Some("Outro aviso".to_owned()),
                message: None,
            };
            let ours = self.inconclusive.contains(&job).then(|| Annotation {
                title: Some(INCONCLUSIVE_TITLE.to_owned()),
                message: Some("rede_d04: INCONCLUSIVO: o Google demorou".to_owned()),
            });
            Ok(std::iter::once(other).chain(ours).collect())
        }
    }

    /// `history`: da mais nova (a atual) para a mais antiga; `None` é uma noite sem o teste de
    /// rede e `Some(true)`, uma execução sem conclusão do Gemini.
    fn fake(history: &[Option<bool>]) -> (Fake, u64) {
        let mut fake = Fake::default();
        let newest = history.len() as u64;
        for (id, night) in (1..=newest).rev().zip(history) {
            if id != newest {
                fake.runs.push(run_of(id, "schedule", "completed", Some("success")));
            }
            let conclusion = if night.is_some() { "success" } else { "skipped" };
            let tests = night.map(|_| "success");
            fake.jobs.insert(id, vec![job(id, NETWORK, Some(conclusion), tests)]);
            if *night == Some(true) {
                fake.inconclusive.push(id);
            }
        }
        (fake, newest)
    }

    #[test]
    fn sequencia_conta_so_as_execucoes_seguidas_sem_conclusao() {
        let count = |history: &[Option<bool>]| {
            let (fake, current) = fake(history);
            inconclusive_streak(&fake, current).unwrap()
        };
        assert_eq!(count(&[Some(false), Some(true), Some(true)]), 0);
        assert_eq!(count(&[Some(true), Some(false), Some(true)]), 1);
        // As noites sem o teste de rede no meio não interrompem a contagem.
        assert_eq!(count(&[Some(true), None, None, Some(true), Some(false)]), 2);
        assert_eq!(count(&[Some(true), None, Some(true), Some(true), Some(true)]), 3);
        assert!(streak_text(2).contains("2 execuções seguidas"));
        assert!(streak_text(3).contains("3 execuções seguidas ou mais"));
    }

    #[test]
    fn aviso_do_gemini_e_lido_pelo_titulo() {
        let (fake, _) = fake(&[Some(true), Some(false)]);
        let warning = inconclusive_warning(&fake, 2).unwrap().unwrap();
        assert!(warning.contains("INCONCLUSIVO"));
        assert_eq!(inconclusive_warning(&fake, 1).unwrap(), None);
    }

    #[test]
    fn as_respostas_do_github_sao_lidas() {
        let run: Run = serde_json::from_str(
            r#"{"id": 1, "status": "completed", "conclusion": "failure", "event": "schedule",
                "head_branch": "main", "html_url": "https://x", "run_attempt": 1}"#,
        )
        .unwrap();
        assert_eq!(run.head_branch.as_deref(), Some("main"));
        let job: Job = serde_json::from_str(
            r#"{"id": 2, "name": "Windows · E2E / rodar", "status": "queued", "conclusion": null,
                "html_url": "https://x"}"#,
        )
        .unwrap();
        assert!(job.steps.is_empty() && !tests_ended(&job));
    }

    /// Os nomes daqui são os dos workflows: renomear um lá sem mudar aqui faria a noite
    /// repetir o mesmo commit e a Release nunca aceitar o completo.
    #[test]
    fn os_nomes_existem_nos_workflows() {
        let read = |name: &str| {
            fs::read_to_string(workspace_root().join(".github/workflows").join(name)).unwrap()
        };
        let long = read(WORKFLOW);
        for name in FULL {
            assert!(long.contains(&format!("\n    name: {name}\n")), "falta o job {name}");
        }
        assert!(long.contains(&format!("::warning title={INCONCLUSIVE_TITLE}::")));
        assert!(long.contains("\nname: Testes longos\n"));
        let common = read("comum.yml");
        assert!(common.contains(&format!("\n      - name: {TEST_STEP}\n")));
        assert!(common.contains("\n    name: rodar\n"));
    }
}
