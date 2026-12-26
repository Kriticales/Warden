//! Publicar uma versão final (ARCHITECTURE §11.1 item 2): commit e tag na linha de
//! publicação, envio protegido para a `main` e a tag `vX.Y.Z` do GitHub, e a Release.
//!
//! Cada etapa é uma função à parte e ou usa a rede ou usa o histórico, nunca os dois: quem tem
//! a trava do pack a segura só nas etapas locais (ADR-0078). [`publish`], [`remote_status`] e
//! [`retry_release`] são as etapas em sequência, para quem não precisa separá-las.
//!
//! Ordem e garantias:
//! 1. [`read_remote`] (rede): lê as referências do GitHub.
//! 2. [`prepare`] (histórico): se a `main` e a tag de lá forem a publicação desta versão montada
//!    aqui numa tentativa anterior (o envio chegou, mas a resposta se perdeu ou o app fechou
//!    antes de registrar), não há o que enviar. Se a `main` de lá não for a última publicação
//!    deste computador, para com [`Error::RemoteDiverged`] — a menos que a pessoa tenha
//!    confirmado "Substituir o GitHub pelo que está aqui" para exatamente o commit que viu
//!    ([`ReplaceRemote`]). Senão, monta commit e tag como objetos soltos, sem mudar nenhuma
//!    referência.
//! 3. [`send`] (rede): envia commit e tag juntos (`atomic`, que o GitHub aceita); o servidor só
//!    aceita se a `main` e a tag dele ainda forem as lidas na etapa 1. Falhou até aqui: a versão
//!    não conta como publicada neste computador.
//! 4. [`record_publication`] (histórico): grava as referências locais (versão "publicada", com
//!    Release pendente).
//! 5. [`create_release`] (rede): cria a Release. Falhou aqui: [`Error::ReleasePending`];
//!    [`retry_release`] cria só ela.
//! 6. [`record_release`] (histórico): tira a marca de Release pendente.
//!
//! Entre [`prepare`] e [`record_publication`] não pode haver outra publicação do mesmo pack:
//! quem chama as etapas garante isso.
//!
//! O [`crate::PackRepo`] nunca atravessa um `await` (a `git2::Repository` não é `Sync`):
//! cada etapa com o histórico abre o repositório de novo.

use std::path::Path;

use git2::Oid;
use semver::Version;
use serde::{Deserialize, Serialize};
use warden_core::CancellationToken;

use super::line::{PreparedPublication, PublishRequest};
use super::transport::{Advertisement, GitRemote, RefUpdate};
use crate::error::{Error, Result};
use crate::github::{GithubClient, ReleaseInfo, RepoRef};
use crate::repo::PackRepo;
use crate::versions::{parse_version, tag_name};

/// A referência que o link do pack serve.
const MAIN_REF: &str = "refs/heads/main";

/// A `main` do GitHub comparada com a última publicação deste computador.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    /// Commit da `main` do GitHub (`None`: repositório vazio).
    pub remote_main: Option<String>,
    /// A `main` do GitHub é a última publicação daqui (ou os dois estão vazios), ou um envio
    /// anterior desta mesma versão que chegou sem que a resposta voltasse ([`already_sent`]).
    pub in_sync: bool,
}

/// Confirmação de "Substituir o GitHub pelo que está aqui": só vale se a `main` do GitHub
/// ainda for a que a pessoa viu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceRemote {
    /// Commit da `main` do GitHub quando a divergência foi mostrada (`None`: vazia).
    pub expected_main: Option<String>,
}

/// Uma publicação feita.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Published {
    /// Versão publicada.
    pub version: String,
    /// Link do pack (`…/main/pack.toml`).
    pub pack_link: String,
    /// A Release criada (o id serve à E-04).
    pub release: ReleaseInfo,
    /// Notas da versão (para "Copiar texto das notas da versão").
    pub notes: String,
}

fn parse_oid(text: &str) -> Result<Oid> {
    Oid::from_str(text).map_err(|_| Error::Internal(format!("commit inválido: {text}")))
}

/// As referências do GitHub, como [`read_remote`] as leu.
#[derive(Debug, Clone)]
pub struct RemoteRefs {
    repo: RepoRef,
    advertisement: Advertisement,
}

impl RemoteRefs {
    fn get(&self, name: &str) -> Option<Oid> {
        self.advertisement.refs.get(name).copied()
    }

    fn main(&self) -> Option<Oid> {
        self.get(MAIN_REF)
    }

    /// Compara a `main` lida com a ponta da linha de publicação deste computador
    /// ([`PackRepo::publish_line_tip`]).
    #[must_use]
    pub fn status(&self, line_tip: Option<Oid>) -> RemoteStatus {
        let main = self.main();
        RemoteStatus {
            remote_main: main.map(|oid| oid.to_string()),
            in_sync: main == line_tip,
        }
    }
}

/// O que falta enviar de uma publicação: o pacote de objetos e a troca protegida das
/// referências.
#[derive(Debug, Clone)]
struct Push {
    updates: [RefUpdate; 2],
    pack: Vec<u8>,
    atomic: bool,
}

/// Uma publicação montada por [`prepare`], pronta para as etapas seguintes.
#[derive(Debug, Clone)]
pub struct ReadyPublication {
    repo: RepoRef,
    publication: PreparedPublication,
    /// `None`: um envio anterior já chegou ao GitHub.
    push: Option<Push>,
}

impl ReadyPublication {
    /// O commit, a tag e os textos da publicação.
    #[must_use]
    pub fn publication(&self) -> &PreparedPublication {
        &self.publication
    }

    /// O resultado da publicação, com a Release já criada.
    #[must_use]
    pub fn into_published(self, client: &GithubClient, release: ReleaseInfo) -> Published {
        Published {
            version: self.publication.version.to_string(),
            pack_link: client.endpoints().pack_link(&self.repo),
            release,
            notes: self.publication.notes,
        }
    }
}

/// Lê as referências do GitHub. Só usa a rede.
///
/// Erros: os de leitura do GitHub ([`Error::GithubTokenRejected`],
/// [`Error::GithubRepoNotFound`], [`Error::GithubOffline`]…).
pub async fn read_remote(
    client: &GithubClient,
    repo: &RepoRef,
    cancel: &CancellationToken,
) -> Result<RemoteRefs> {
    let advertisement = GitRemote::new(client, repo)?.advertisement(cancel).await?;
    Ok(RemoteRefs {
        repo: repo.clone(),
        advertisement,
    })
}

fn tag_ref(version: &Version) -> String {
    format!("refs/tags/{}", tag_name(version))
}

/// A publicação de `version` que um envio anterior deixou no GitHub sem registro aqui.
fn sent_publication(
    repo: &PackRepo,
    remote: &RemoteRefs,
    version: &Version,
) -> Result<Option<PreparedPublication>> {
    repo.unrecorded_publication(version, remote.main(), remote.get(&tag_ref(version)))
}

/// Se o que [`read_remote`] leu é um envio anterior de `version`, feito aqui, que o GitHub
/// recebeu sem que a resposta chegasse: não é uma mudança de fora, e publicar de novo só o
/// registra. É a mesma conferência de [`prepare`]. Só usa o histórico.
///
/// Erros: versão inválida; falhas do git.
pub fn already_sent(root: &Path, remote: &RemoteRefs, version: &str) -> Result<bool> {
    let version = parse_version(version)?;
    Ok(sent_publication(&PackRepo::open(root)?, remote, &version)?.is_some())
}

/// Monta a publicação de `request.version` sobre o que [`read_remote`] leu. Só usa o histórico
/// e só grava objetos: nenhuma referência muda. Quem chama já passou por
/// [`PackRepo::check_publishable`] antes de ir à rede: uma versão já publicada chega aqui como
/// divergência, porque a tag dela está no GitHub.
///
/// Erros: [`Error::RemoteDiverged`]; os de [`PackRepo::prepare_publication`].
pub fn prepare(
    root: &Path,
    remote: &RemoteRefs,
    request: &PublishRequest<'_>,
    replace: Option<&ReplaceRemote>,
) -> Result<ReadyPublication> {
    let version = parse_version(request.version)?;
    let tag_ref = tag_ref(&version);
    let remote_main = remote.main();
    let remote_tag = remote.get(&tag_ref);
    let pack_repo = PackRepo::open(root)?;
    if let Some(publication) = sent_publication(&pack_repo, remote, &version)? {
        return Ok(ReadyPublication {
            repo: remote.repo.clone(),
            publication,
            push: None,
        });
    }
    let diverged = remote_main != pack_repo.publish_line_tip()? || remote_tag.is_some();
    if diverged {
        let confirmed = replace.is_some_and(|replace| {
            replace
                .expected_main
                .as_deref()
                .map(parse_oid)
                .transpose()
                .ok()
                == Some(remote_main)
        });
        if !confirmed {
            return Err(Error::RemoteDiverged {
                repo: remote.repo.full_name(),
            });
        }
    }
    let publication = pack_repo.prepare_publication(request)?;
    let pack = pack_repo.publication_pack(&publication, remote_main)?;
    let updates = [
        RefUpdate {
            name: MAIN_REF.to_owned(),
            old: remote_main,
            new: publication.commit,
        },
        RefUpdate {
            name: tag_ref,
            old: remote_tag,
            new: publication.tag,
        },
    ];
    Ok(ReadyPublication {
        repo: remote.repo.clone(),
        publication,
        push: Some(Push {
            updates,
            pack,
            atomic: remote.advertisement.atomic,
        }),
    })
}

/// Envia a publicação ao GitHub, se um envio anterior já não tiver chegado. Só usa a rede; o
/// histórico local fica como estava até [`record_publication`].
///
/// Erros: cancelamento; [`Error::RemoteDiverged`] se a `main` ou a tag mudou no GitHub depois
/// de [`read_remote`]; [`Error::PushRejected`]; os do GitHub.
pub async fn send(
    client: &GithubClient,
    ready: &ReadyPublication,
    cancel: &CancellationToken,
) -> Result<()> {
    if cancel.is_cancelled() {
        return Err(Error::Core(warden_core::CoreError::Cancelled));
    }
    let Some(push) = &ready.push else {
        return Ok(());
    };
    GitRemote::new(client, &ready.repo)?
        .push(&push.updates, &push.pack, push.atomic, cancel)
        .await
}

/// Registra no histórico a publicação já enviada: a versão passa a "publicada, Release
/// pendente".
///
/// Erros: os de [`PackRepo::record_publication`].
pub fn record_publication(root: &Path, ready: &ReadyPublication) -> Result<()> {
    PackRepo::open(root)?.record_publication(&ready.publication)?;
    tracing::info!(
        versao = %ready.publication.version,
        repo = %ready.repo.full_name(),
        "versão enviada ao GitHub"
    );
    Ok(())
}

/// Cria a Release da publicação já registrada. Só usa a rede: a marca de Release pendente
/// fica até [`record_release`].
///
/// Erros: [`Error::ReleasePending`], com o erro do GitHub dentro.
pub async fn create_release(
    client: &GithubClient,
    ready: &ReadyPublication,
) -> Result<ReleaseInfo> {
    let publication = &ready.publication;
    client
        .create_release(
            &ready.repo,
            &tag_name(&publication.version),
            &publication.release_name,
            &publication.notes,
        )
        .await
        .map_err(|error| Error::ReleasePending {
            version: publication.version.to_string(),
            source: Box::new(error),
        })
}

/// Registra no histórico que a Release de `version` foi criada.
///
/// Erros: os de [`PackRepo::record_release`].
pub fn record_release(root: &Path, version: &Version) -> Result<()> {
    PackRepo::open(root)?.record_release(version)
}

/// Compara a `main` do GitHub com a última publicação daqui: [`read_remote`] e
/// [`RemoteRefs::status`].
///
/// Erros: os de [`read_remote`] e do histórico.
pub async fn remote_status(
    client: &GithubClient,
    root: &Path,
    repo: &RepoRef,
    cancel: &CancellationToken,
) -> Result<RemoteStatus> {
    let remote = read_remote(client, repo, cancel).await?;
    Ok(remote.status(PackRepo::open(root)?.publish_line_tip()?))
}

/// Publica a versão final `request.version` no repositório `repo`: todas as etapas, em ordem.
///
/// Erros: os de [`PackRepo::prepare_publication`]; [`Error::RemoteDiverged`];
/// [`Error::PushRejected`]; os do GitHub; [`Error::ReleasePending`] quando o envio deu certo
/// e só a Release falhou (a versão já conta como publicada).
pub async fn publish(
    client: &GithubClient,
    root: &Path,
    repo: &RepoRef,
    request: &PublishRequest<'_>,
    replace: Option<&ReplaceRemote>,
    cancel: &CancellationToken,
) -> Result<Published> {
    // Confere antes de qualquer pedido de rede (versão final, não publicada…).
    PackRepo::open(root)?.check_publishable(request.version)?;
    let remote = read_remote(client, repo, cancel).await?;
    let ready = prepare(root, &remote, request, replace)?;
    send(client, &ready, cancel).await?;
    record_publication(root, &ready)?;
    let release = create_release(client, &ready).await?;
    record_release(root, &ready.publication.version)?;
    Ok(ready.into_published(client, release))
}

/// "Tentar de novo" de uma versão "publicada, Release pendente": cria só a Release, com o
/// nome e as notas gravados na publicação.
///
/// Erros: [`Error::VersionNotFound`] se a versão não foi publicada; os do GitHub.
pub async fn retry_release(
    client: &GithubClient,
    root: &Path,
    repo: &RepoRef,
    version: &str,
) -> Result<Published> {
    let version = parse_version(version)?;
    let (name, notes) = PackRepo::open(root)?.published_release_text(&version)?;
    let release = client
        .create_release(repo, &tag_name(&version), &name, &notes)
        .await?;
    record_release(root, &version)?;
    Ok(Published {
        version: version.to_string(),
        pack_link: client.endpoints().pack_link(repo),
        release,
        notes,
    })
}
