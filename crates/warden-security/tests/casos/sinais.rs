//! Os sinais conhecidos: os valores e as sequências de chamadas de cada fonte.

use super::{Case, Where};

pub(crate) const SIGNALS: &[Case] = &[
    // fractureiser, docs/tech.md, estágio 1.
    Case {
        rule: "fractureiser-enderecos",
        values: Where::Inside(&["85.217.144.130", "107.189.3.101", "files-8ie.pages.dev"]),
        lookalikes: &["85.217.144.13", "files.pages.dev"],
    },
    Case {
        rule: "fractureiser-marca",
        values: Where::Whole(&["neko.run"]),
        lookalikes: &["neko.runtime"],
    },
    Case {
        rule: "fractureiser-classes",
        values: Where::File(&[
            "«dev/neko/nekoclient/»Client.class",
            "«dev/neko/nekoinjector/»Injector.class",
        ]),
        lookalikes: &[
            "dev/neko/outromod/Client.class",
            "a/dev/neko/nekoclient/A.class",
        ],
    },
    // fractureiser, docs/tech.md, "Stage 3b", e jar-infection-scanner (`files`).
    Case {
        rule: "skyrage-enderecos",
        values: Where::Inside(&[
            "connect.skyrage.de",
            "t23e7v6uz8idz87ehugwq.skyrage.de",
            "95.214.27.172",
        ]),
        lookalikes: &["connect.skyrage.org", "95.214.27.17"],
    },
    Case {
        rule: "skyrage-endereco-dos-arquivos",
        values: Where::Inside(&["files.skyrage.de"]),
        lookalikes: &["files.skyrim.de"],
    },
    Case {
        rule: "skyrage-servicos",
        values: Where::Inside(&[
            "vmd-gnu",
            "microsoft-vm-core",
            "MicrosoftEdgeUpdateTaskMachineVM",
        ]),
        lookalikes: &["MicrosoftEdgeUpdateTaskMachineCore"],
    },
    // jNeedle, SessionLogger.kt (sem a senha) e WeirdUtils.kt (lá em Base64).
    Case {
        rule: "session-logger-webhook",
        values: Where::Inside(&["https://discord.«com/api/webhooks/1080547824590139432/»"]),
        lookalikes: &["https://discord.com/api/webhooks/1080547824590139433/"],
    },
    Case {
        rule: "weird-utils-pastebin",
        values: Where::Inside(&[
            "«»aHR0cHM6Ly9wYXN0ZWJpbi5jb20vcmF3LzRMaG5EQ3Rm",
            "https://«pastebin.com/raw/4LhnDCtf»",
        ]),
        lookalikes: &["https://pastebin.com/raw/4LhnDCtg"],
    },
    // JarMalwareScanner, um arquivo por programa.
    Case {
        rule: "silent-raven",
        // Só o começo do código do robô, em texto e em Base64.
        values: Where::Inside(&[
            "7516557057:AAGG",
            "NzUxNjU1NzA1NzpBQUdH",
            "bot=«NzUxNjU1NzA1NzpBQUdH»",
            "[SilentRaven]",
        ]),
        lookalikes: &["7516557057", "SilentRaven"],
    },
    Case {
        rule: "ladroes-de-conta-classes",
        values: Where::File(&[
            "«com/silentraven/»Mod.class",
            "«qw/chudvvick/»myth/Main.class",
            "«kingDavid/»a/«FirstRun».class",
        ]),
        lookalikes: &[
            "com/silentravens/Mod.class",
            "kingDavid/Biblia.class",
            "qw/Mod.class",
            "a/com/silentraven/Mod.class",
            "a/qw/chudvvick/A.class",
            "a/kingDavid/FirstRun.class",
        ],
    },
    Case {
        rule: "curium-textos",
        values: Where::Inside(&[
            "wss://«curium.su»",
            "2f1c103b39044c312a0e",
            "2f060f7c2f1c103b39044c34290816273e0c117c020c1625231b091f2d070335291b",
            "e073aad888188992f585c821a1f493",
        ]),
        lookalikes: &["wss://curium.example"],
    },
    Case {
        rule: "donutsmp-enderecos",
        values: Where::Inside(&["https://«api.donutsmp.dev»/"]),
        // O endereço verdadeiro do servidor.
        lookalikes: &["https://api.donutsmp.net/"],
    },
    Case {
        rule: "adamrat-enderecos",
        values: Where::Inside(&[
            "https://ez.«klavs-mazins.workers.dev»",
            "https://media.«discordapp.net/attachments/1391889957127458926»/",
        ]),
        lookalikes: &["https://exemplo.workers.dev"],
    },
    Case {
        rule: "adamrat-metodos",
        values: Where::Method(&["vindduaptdqxujr", "daleoxrvhs"]),
        lookalikes: &["daleoxrvh"],
    },
    Case {
        rule: "adamrat-arquivo",
        values: Where::File(&["lk1gs64i84.txt"]),
        lookalikes: &["docs/lk1gs64i84.txt", "lk1gs64i84.txt.bak"],
    },
];

const CLASS: &str = "java/lang/Class";
const FOR_NAME: &str = "forName(Ljava/lang/String;)Ljava/lang/Class;";
const STRING: &str = "java/lang/String";
const FROM_BYTES: &str = "<init>([B)V";
const BASE64: &str = "java/util/Base64";
const DECODER: &str = "java/util/Base64$Decoder";
const GET_DECODER: &str = "getDecoder()Ljava/util/Base64$Decoder;";
const DECODE_TEXT: &str = "decode(Ljava/lang/String;)[B";
const CONCAT: &str = "concat(Ljava/lang/String;)Ljava/lang/String;";
const FILE: &str = "java/io/File";
const GET_PATH: &str = "getPath()Ljava/lang/String;";
const RUNTIME: &str = "java/lang/Runtime";
const GET_RUNTIME: &str = "getRuntime()Ljava/lang/Runtime;";
const EXEC: &str = "exec([Ljava/lang/String;)Ljava/lang/Process;";
const PROCESS: &str = "java/lang/Process";
const THREAD: &str = "java/lang/Thread";
const BUILDER: &str = "java/lang/StringBuilder";
const APPEND: &str = "append(Ljava/lang/String;)Ljava/lang/StringBuilder;";

/// As sequências de chamadas, como nas fontes: dono e método com descritor.
pub(crate) const SEQUENCES: &[(&str, &[(&str, &str)])] = &[
    // nekodetector, Detector.java, SIG1.
    (
        "fractureiser-estagio0-sequencia",
        &[
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (CLASS, FOR_NAME),
            (
                CLASS,
                "getConstructor([Ljava/lang/Class;)Ljava/lang/reflect/Constructor;",
            ),
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (STRING, FROM_BYTES),
            (
                "java/net/URL",
                "<init>(Ljava/lang/String;Ljava/lang/String;ILjava/lang/String;)V",
            ),
            (
                "java/lang/reflect/Constructor",
                "newInstance([Ljava/lang/Object;)Ljava/lang/Object;",
            ),
            (
                CLASS,
                "forName(Ljava/lang/String;ZLjava/lang/ClassLoader;)Ljava/lang/Class;",
            ),
            (STRING, FROM_BYTES),
            (
                CLASS,
                "getMethod(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            ),
            (
                "java/lang/reflect/Method",
                "invoke(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
            ),
        ],
    ),
    // nekodetector, Detector.java, SIG2.
    (
        "fractureiser-comando-escondido",
        &[
            (RUNTIME, GET_RUNTIME),
            (BASE64, GET_DECODER),
            (STRING, CONCAT),
            (DECODER, DECODE_TEXT),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
        ],
    ),
    // jNeedle, Skyrage.kt, Upd1.
    (
        "skyrage-atualizador",
        &[
            (BASE64, GET_DECODER),
            (STRING, CONCAT),
            (DECODER, DECODE_TEXT),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
            (PROCESS, "waitFor()I"),
            (THREAD, "sleep(J)V"),
            (FILE, "delete()Z"),
            (THREAD, "sleep(J)V"),
            (STRING, "getBytes()[B"),
            (BASE64, GET_DECODER),
            (DECODER, DECODE_TEXT),
        ],
    ),
    // jNeedle, Skyrage.kt, Upd2.
    (
        "skyrage-instalador",
        &[
            (RUNTIME, GET_RUNTIME),
            (BUILDER, "<init>()V"),
            (BUILDER, APPEND),
            (BASE64, "getEncoder()Ljava/util/Base64$Encoder;"),
            (
                "java/util/Base64$Encoder",
                "encodeToString([B)Ljava/lang/String;",
            ),
            (BUILDER, APPEND),
            (BUILDER, "toString()Ljava/lang/String;"),
            (STRING, FROM_BYTES),
            (FILE, GET_PATH),
            (RUNTIME, EXEC),
            (PROCESS, "waitFor()I"),
            (FILE, "delete()Z"),
        ],
    ),
    // jNeedle, Yoinkrat.kt.
    (
        "yoinkrat-webhooks",
        &[
            (
                "java/util/Arrays",
                "asList([Ljava/lang/Object;)Ljava/util/List;",
            ),
            (BASE64, GET_DECODER),
            ("java/util/Random", "<init>()V"),
            ("java/util/Random", "nextInt(I)I"),
            ("java/util/List", "get(I)Ljava/lang/Object;"),
            (STRING, "getBytes(Ljava/nio/charset/Charset;)[B"),
            (DECODER, "decode([B)[B"),
            (STRING, FROM_BYTES),
            (THREAD, "<init>(Ljava/lang/Runnable;)V"),
            (THREAD, "start()V"),
        ],
    ),
];
