//! Como o jogo escolhe a skin padrão de quem não tem uma (ADR-0350; conferido no cliente de
//! cada faixa).
//!
//! | Versão | Regra do jogo | Steve clássico |
//! |---|---|---|
//! | antes da 1.8-pre1 | sempre Steve | qualquer UUID |
//! | 1.8-pre1 a 22w44a (1.19.2) | `hashCode() & 1`: Steve ou Alex | hash par |
//! | 22w45a (1.19.3) em diante | `floorMod(hashCode(), 18)`: 9 de braço fino e 9 de braço largo | resto 15 |
//!
//! Nenhum UUID serve às duas últimas: resto 15 numa divisão por 18 só sai de hash ímpar.

use crate::range::{has_alex, has_eighteen_skins};

/// Quantas skins padrão o jogo tem desde o 22w45a.
const SKIN_COUNT: i32 = 18;

/// A posição do Steve de braço largo na lista do jogo.
const WIDE_STEVE: i32 = 15;

/// A regra da versão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefaultSkinRule {
    /// Só existe o Steve.
    SteveOnly,
    /// Steve ou Alex, pelo último bit do hash.
    SteveOrAlex,
    /// Uma das 18.
    Eighteen,
}

impl DefaultSkinRule {
    /// A regra da versão com este `releaseTime`.
    pub(crate) fn for_release(release_time: &str) -> Self {
        if has_eighteen_skins(release_time) {
            Self::Eighteen
        } else if has_alex(release_time) {
            Self::SteveOrAlex
        } else {
            Self::SteveOnly
        }
    }

    /// Se o jogo mostra o Steve clássico, de braço largo, para um UUID com este hash.
    pub(crate) fn is_classic_steve(self, hash: i32) -> bool {
        match self {
            Self::SteveOnly => true,
            Self::SteveOrAlex => hash & 1 == 0,
            Self::Eighteen => hash.rem_euclid(SKIN_COUNT) == WIDE_STEVE,
        }
    }

    /// O próprio hash, se ele já der o Steve clássico; senão, um vizinho que dê.
    pub(crate) fn classic_steve_hash(self, hash: i32) -> i32 {
        if self.is_classic_steve(hash) {
            return hash;
        }
        match self {
            Self::SteveOnly => hash,
            Self::SteveOrAlex => hash & !1,
            Self::Eighteen => {
                let step = WIDE_STEVE - hash.rem_euclid(SKIN_COUNT);
                // Nas pontas do `i32` o vizinho certo fica do outro lado.
                hash.checked_add(step)
                    .unwrap_or_else(|| hash.wrapping_add(step - SKIN_COUNT * step.signum()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::offline::{OfflineProfile, OfflineUuid};

    const RULES: [DefaultSkinRule; 3] = [
        DefaultSkinRule::SteveOnly,
        DefaultSkinRule::SteveOrAlex,
        DefaultSkinRule::Eighteen,
    ];

    /// `releaseTime` do manifesto: a primeira e a última versão de cada regra.
    const V1_7_10: &str = "2014-05-14T17:29:23+00:00";
    const V14W34D: &str = "2014-08-20T12:46:59+00:00";
    const V1_8_PRE1: &str = "2014-08-21T13:56:26+00:00";
    const V22W44A: &str = "2022-11-02T13:15:43+00:00";
    const V22W45A: &str = "2022-11-09T14:30:16+00:00";
    const V26_4_1: &str = "2026-12-17T14:36:40+00:00";

    /// Nome, UUID do Java e a skin que a classe do próprio jogo devolveu para ele na 1.19.2
    /// (`steve` é de braço largo; `alex`, de braço fino) e na 26.4.1. A mesma pergunta a 30
    /// versões, da 1.8 à 26.4.1, deu uma destas duas respostas (ADR-0350). As 18 skins aparecem.
    const FROM_GAME: [(&str, &str, &str, &str); 20] = [
        (
            "Jogador",
            "2795c4b4-1ca4-3ec3-b9e1-710a2039743b",
            "steve",
            "slim/zuri",
        ),
        (
            "Steve",
            "5627dd98-e6be-3c21-b8a8-e92344183641",
            "alex",
            "wide/efe",
        ),
        (
            "Alex",
            "36532b5e-c442-3dbb-a24c-c7e55d0f979a",
            "steve",
            "slim/makena",
        ),
        (
            "WardenTest",
            "6c5aa2b1-c084-39d7-99a8-edc5b372e5f9",
            "steve",
            "slim/zuri",
        ),
        (
            "Notch",
            "b50ad385-829d-3141-a216-7e7d7539ba7f",
            "steve",
            "slim/makena",
        ),
        (
            "Steve_BR",
            "57478077-5cb4-361f-9193-ea65ba9f8bd3",
            "steve",
            "wide/ari",
        ),
        (
            "abc",
            "3d5cec06-bd15-31fa-982f-5dac8c06f1c7",
            "alex",
            "wide/steve",
        ),
        (
            "Nome_3",
            "df9f517d-5b59-3bee-b565-ce51a62374db",
            "alex",
            "slim/ari",
        ),
        (
            "Nome_5",
            "36160597-ec41-3e8c-a9dd-99abfadc6f69",
            "alex",
            "wide/zuri",
        ),
        (
            "Nome_7",
            "9f6afb11-7437-3187-b578-be119da2c177",
            "steve",
            "wide/kai",
        ),
        (
            "Nome_10",
            "9c7ea02f-5fd8-3cd3-836c-166fd65014e0",
            "alex",
            "wide/alex",
        ),
        (
            "Nome_11",
            "85cc7713-cde1-31d2-8bc2-c72e95b55c6a",
            "alex",
            "slim/noor",
        ),
        (
            "Nome_17",
            "c8192c22-9f7f-374f-954a-12939f7ed5ab",
            "alex",
            "slim/kai",
        ),
        (
            "Nome_20",
            "1cf42789-2dba-3154-b012-8e2417570779",
            "steve",
            "slim/steve",
        ),
        (
            "Nome_21",
            "54f76eff-0756-3635-a664-d8714b678a1e",
            "alex",
            "wide/makena",
        ),
        (
            "Nome_22",
            "362b9933-c82e-3e75-bc06-63bfc2360533",
            "steve",
            "slim/efe",
        ),
        (
            "Nome_25",
            "a584a17b-68f9-39e6-83b8-4d8aa3a5e2ac",
            "alex",
            "slim/sunny",
        ),
        (
            "Nome_27",
            "2e81ecb9-e300-3a95-a4c0-da1daf65b63f",
            "steve",
            "wide/sunny",
        ),
        (
            "Nome_34",
            "f9b9e075-fe26-3133-998b-3f17394cbbc7",
            "steve",
            "slim/alex",
        ),
        (
            "Nome_40",
            "3ecaca9b-4fd0-37a0-90ec-2dbedf4e8085",
            "steve",
            "wide/noor",
        ),
    ];

    fn hash_of(uuid: &str) -> i32 {
        let hex = uuid.replace('-', "");
        (0..4)
            .map(|word| u32::from_str_radix(&hex[word * 8..word * 8 + 8], 16).unwrap())
            .fold(0, |hash, word| hash ^ word)
            .cast_signed()
    }

    #[test]
    fn regra_igual_a_resposta_do_jogo() {
        for (name, uuid, with_alex, with_eighteen) in FROM_GAME {
            let hash = hash_of(uuid);
            assert!(DefaultSkinRule::SteveOnly.is_classic_steve(hash), "{name}");
            assert_eq!(
                DefaultSkinRule::SteveOrAlex.is_classic_steve(hash),
                with_alex == "steve",
                "{name}"
            );
            assert_eq!(
                DefaultSkinRule::Eighteen.is_classic_steve(hash),
                with_eighteen == "wide/steve",
                "{name}"
            );
        }
    }

    #[test]
    fn faixas_pela_data_da_versao() {
        for (release, rule) in [
            (V1_7_10, DefaultSkinRule::SteveOnly),
            (V14W34D, DefaultSkinRule::SteveOnly),
            (V1_8_PRE1, DefaultSkinRule::SteveOrAlex),
            (V22W44A, DefaultSkinRule::SteveOrAlex),
            (V22W45A, DefaultSkinRule::Eighteen),
            (V26_4_1, DefaultSkinRule::Eighteen),
        ] {
            assert_eq!(DefaultSkinRule::for_release(release), rule, "{release}");
        }
    }

    /// Valores fixos: mudar um deles recomeça conquistas e estatísticas nos mundos de quem já
    /// joga (ADR-0350).
    #[test]
    fn uuid_de_cada_faixa_nao_muda() {
        for (name, release, expected) in [
            ("Jogador", V1_7_10, "2795c4b4-1ca4-3ec3-b9e1-710a2039743b"),
            ("Jogador", V22W44A, "2795c4b4-1ca4-3ec3-b9e1-710a2039743b"),
            ("Jogador", V26_4_1, "2795c4b4-1ca4-3ec3-b9e1-710a20397430"),
            ("Steve", V1_7_10, "5627dd98-e6be-3c21-b8a8-e92344183641"),
            ("Steve", V22W44A, "5627dd98-e6be-3c21-b8a8-e92344183640"),
            ("Steve", V26_4_1, "5627dd98-e6be-3c21-b8a8-e92344183645"),
            // Já dava o Steve clássico nas 18: continua o do jogo.
            ("abc", V26_4_1, "3d5cec06-bd15-31fa-982f-5dac8c06f1c7"),
        ] {
            let uuid = OfflineProfile::from_name(name).unwrap().uuid(release);
            assert_eq!(uuid.hyphenated(), expected, "{name} em {release}");
        }
    }

    #[test]
    fn hash_nas_pontas_do_i32() {
        for hash in (i32::MIN..i32::MIN + 40).chain(i32::MAX - 40..=i32::MAX) {
            let steve = DefaultSkinRule::Eighteen.classic_steve_hash(hash);
            assert!(DefaultSkinRule::Eighteen.is_classic_steve(steve), "{hash}");
            assert!(hash.abs_diff(steve) < 18, "{hash} → {steve}");
        }
    }

    proptest! {
        #[test]
        fn qualquer_nome_da_o_steve_classico_em_toda_faixa(name in "[A-Za-z0-9_]{3,16}") {
            let profile = OfflineProfile::from_name(&name).unwrap();
            let natural = OfflineUuid::for_name(&profile.name);
            for (release, rule) in [V1_7_10, V22W44A, V26_4_1].into_iter().zip(RULES) {
                let uuid = profile.uuid(release);
                let text = uuid.hyphenated();
                prop_assert!(rule.is_classic_steve(hash_of(&text)), "{} em {}", text, release);
                prop_assert_eq!(&text[14..15], "3");
                prop_assert!(matches!(&text[19..20], "8" | "9" | "a" | "b"));
                // Só o último bloco muda, e só quando precisa.
                prop_assert_eq!(&text[..28], &natural.hyphenated()[..28]);
                if rule.is_classic_steve(hash_of(&natural.hyphenated())) {
                    prop_assert_eq!(uuid, natural);
                }
            }
        }

        #[test]
        fn nomes_diferentes_dao_uuids_diferentes(
            one in "[A-Za-z0-9_]{3,16}",
            other in "[A-Za-z0-9_]{3,16}",
        ) {
            prop_assume!(one != other);
            let (one, other) = (
                OfflineProfile::from_name(&one).unwrap(),
                OfflineProfile::from_name(&other).unwrap(),
            );
            for release in [V1_7_10, V22W44A, V26_4_1] {
                prop_assert_ne!(one.uuid(release), other.uuid(release));
            }
        }
    }
}
