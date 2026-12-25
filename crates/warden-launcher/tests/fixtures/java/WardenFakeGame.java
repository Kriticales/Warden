import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStreamReader;
import java.io.OutputStreamWriter;
import java.io.Writer;
import java.lang.management.ManagementFactory;
import java.net.Socket;
import java.nio.charset.Charset;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

/**
 * Jogo simulado dos testes da warden-launcher (ROADMAP L-02, CA-T13-02, CA-T13-03, CA-T13-07).
 *
 * Compilado para Java 8 (roda do 8 ao 25):
 *   javac --release 8 -encoding UTF-8 -d . WardenFakeGame.java
 *
 * Modos (primeiro argumento):
 *   acentos            escreve linhas com acentos no stdout e no stderr (texto e evento XML do
 *                      log4j) e sai com 0;
 *   filhos N           abre N processos filhos (este programa no modo "dormir"), que herdam o
 *                      stdout, e fica vivo escrevendo um batimento;
 *   janela N           abre um processo filho (este programa no modo "janela-filha"), que herda o
 *                      stdout, espera ele abrir e sai com o código N: o Crash Assistant e a tela de
 *                      erro do Fabric abrem a janela deles assim;
 *   janela-filha       filho: grava janela-aberta.txt na pasta do jogo, escreve o pid e um
 *                      batimento a cada 100 ms, até aparecer fechar-janela.txt na mesma pasta;
 *   dormir             filho: escreve o pid e um batimento a cada 200 ms, para sempre;
 *   travar             escreve "pronto" e fica parado num laço sem fim (jogo travado);
 *   marcadores MS      espera MS ms, escreve os marcadores de "carregou" do Minecraft 1.13+
 *                      (som e atlas de blocos), espera mais MS/2 ms, escreve o de "entrou no
 *                      mundo", ocupa 64 MB de memória e fica vivo escrevendo um batimento
 *                      (L-10, tempos de carregamento e RAM do processo);
 *   culpado MS NOME... como "marcadores", mas se em mods/ (na pasta do jogo) houver um jar
 *                      começando por cada NOME (os nomes vão até o primeiro argumento com
 *                      "--", os do jogo), falha ao entrar no mundo como o Minecraft
 *                      ("Couldn't place player in world" e a exceção) e fica vivo, calado;
 *                      senão entra no mundo e fica vivo (D-12, busca do culpado). Com
 *                      `--quickPlaySingleplayer NOME`, lê saves/NOME/level.dat e escreve a
 *                      primeira linha ("semente=…", do servidor simulado); sem o arquivo, falha
 *                      como o Minecraft ao abrir um mundo que não existe e sai com 1. No mundo,
 *                      fecha quando o teste manda (ver EXIT_FILE);
 *   args               escreve cada argumento recebido, um por linha, entre colchetes;
 *   sair N             sai com o código N;
 *   crash              grava crash-reports/crash-teste-client.txt e sai com -1;
 *   crash-npe          grava um crash report "Ticking entity" com NullPointerException num mod,
 *                      com números (linhas da pilha, índice do jar, coordenadas, horário e
 *                      nome do arquivo) diferentes a cada execução, e sai com -1 (D-06: a
 *                      mesma causa com números diferentes vira uma linha só em Travamentos);
 *   uuid NOME...       escreve o UUID offline de cada nome, como o Minecraft calcula;
 *   conectar           entra no servidor do Quick Play (`--quickPlayMultiplayer host:porta`,
 *                      ou `--server`/`--port` antes da 1.20): conecta e manda o nome do
 *                      jogador (`--username`), como o servidor simulado da warden-server espera,
 *                      e fica vivo escrevendo um batimento (L-09, Testar como servidor);
 *   entrar-servidor MS como "conectar", mas antes carrega como o Minecraft 1.13+: espera MS ms,
 *                      escreve o som e o atlas de blocos ("pronto"), por qual argumento entra
 *                      ("--server" ou "--quickPlayMultiplayer") e, depois de conectar,
 *                      "Connected to a modded server" (D-13, busca do culpado com o servidor
 *                      local: quem decide se entrou no mundo é o log do servidor). Conectado,
 *                      fecha quando o teste manda (ver EXIT_FILE).
 */
public final class WardenFakeGame {
    /**
     * Fechar o jogo na hora que o teste escolhe: quando este arquivo aparece na pasta do jogo
     * (gravado inteiro, com troca de nome), o jogo sai com o código escrito nele. Uma segunda
     * palavra diz o que ele deixa antes de sair: "crash" grava um crash report sem avisar no log;
     * "sinal" escreve um sinal de falha sem a exceção que viria depois.
     */
    private static final String EXIT_FILE = "sair-agora.txt";

    private WardenFakeGame() {}

    private static void exitIfAsked() throws Exception {
        File file = new File(EXIT_FILE);
        if (!file.isFile()) {
            return;
        }
        BufferedReader reader = new BufferedReader(new InputStreamReader(new FileInputStream(file), "UTF-8"));
        String[] order;
        try {
            order = reader.readLine().trim().split(" ");
        } finally {
            reader.close();
        }
        if (order.length > 1 && order[1].equals("crash")) {
            File dir = new File("crash-reports");
            dir.mkdirs();
            Writer writer = new OutputStreamWriter(new FileOutputStream(new File(dir, "crash-ao-sair-client.txt")), "UTF-8");
            writer.write("---- Minecraft Crash Report ----\nDescription: Ticking entity\n");
            writer.close();
        } else if (order.length > 1 && order[1].equals("sinal")) {
            System.out.println("[Server thread/ERROR]: Couldn't place player in world");
            System.out.flush();
        }
        System.exit(Integer.parseInt(order[0]));
    }

    private static String pid() {
        String name = ManagementFactory.getRuntimeMXBean().getName();
        int at = name.indexOf('@');
        return at > 0 ? name.substring(0, at) : name;
    }

    /**
     * Entra no servidor do Quick Play (`--quickPlayMultiplayer host:porta`, ou `--server`/`--port`
     * antes da 1.20) e fica vivo escrevendo um batimento. Com `loadMs` ≥ 0, antes carrega como o
     * Minecraft 1.13+ (som e atlas de blocos) e, depois de conectar, escreve "Connected to a
     * modded server".
     */
    private static void joinServer(String[] args, long loadMs) throws Exception {
        String host = null;
        int port = 25565;
        String name = "Jogador";
        String flag = null;
        for (int i = 1; i + 1 < args.length; i++) {
            if (args[i].equals("--quickPlayMultiplayer") || args[i].equals("--server")) {
                flag = args[i];
            }
            if (args[i].equals("--quickPlayMultiplayer")) {
                String target = args[i + 1];
                int colon = target.lastIndexOf(':');
                host = colon > 0 ? target.substring(0, colon) : target;
                port = colon > 0 ? Integer.parseInt(target.substring(colon + 1)) : 25565;
            } else if (args[i].equals("--server")) {
                host = args[i + 1];
            } else if (args[i].equals("--port")) {
                port = Integer.parseInt(args[i + 1]);
            } else if (args[i].equals("--username")) {
                name = args[i + 1];
            }
        }
        if (host == null) {
            System.out.println("[Render thread/INFO]: sem servidor para entrar");
            System.exit(3);
        }
        if (loadMs >= 0) {
            System.out.println("[main/INFO]: Jogo simulado " + pid() + " carregando");
            System.out.flush();
            Thread.sleep(loadMs);
            System.out.println("[Render thread/INFO]: Sound engine started");
            System.out.println("[Render thread/INFO]: Created: 1024x1024x4 minecraft:textures/atlas/blocks.png-atlas");
        }
        if (loadMs >= 0) {
            System.out.println("[Render thread/INFO]: Jogo simulado entra pelo " + flag);
        }
        System.out.println("[Render thread/INFO]: Connecting to " + host + ", " + port);
        System.out.flush();
        Socket socket = new Socket(host, port);
        Writer writer = new OutputStreamWriter(socket.getOutputStream(), "UTF-8");
        writer.write(name + "\n");
        writer.flush();
        if (loadMs >= 0) {
            System.out.println("[Render thread/INFO]: Connected to a modded server.");
        }
        while (true) {
            Thread.sleep(200);
            System.out.println("jogo conectado");
            System.out.flush();
            if (loadMs >= 0) {
                exitIfAsked();
            }
        }
    }

    public static void main(String[] args) throws Exception {
        String mode = args.length > 0 ? args[0] : "";
        if (mode.equals("acentos")) {
            System.out.println("[12:00:00] [main/INFO] [teste/]: Ação, coração, pé, avô, vovó, pão, Über, ñ");
            System.out.println("<log4j:Event logger=\"teste\" timestamp=\"1\" level=\"WARN\" thread=\"Render thread\">");
            System.out.println("  <log4j:Message><![CDATA[Configuração inválida: ç ã õ é]]></log4j:Message>");
            System.out.println("</log4j:Event>");
            System.err.println("Exceção: não foi possível ler o arquivo 'café.txt'");
            System.out.println("file.encoding=" + System.getProperty("file.encoding")
                    + " stdout.encoding=" + System.getProperty("stdout.encoding")
                    + " padrão=" + Charset.defaultCharset());
            System.out.flush();
            System.err.flush();
            System.exit(0);
        } else if (mode.equals("filhos")) {
            int count = Integer.parseInt(args[1]);
            String java = System.getProperty("java.home") + File.separator + "bin" + File.separator + "java";
            String classpath = System.getProperty("java.class.path");
            List<Process> children = new ArrayList<Process>();
            for (int i = 0; i < count; i++) {
                ProcessBuilder builder = new ProcessBuilder(java, "-cp", classpath, "WardenFakeGame", "dormir");
                builder.inheritIO();
                children.add(builder.start());
            }
            System.out.println("pai " + pid() + " abriu " + children.size() + " filhos");
            System.out.flush();
            while (true) {
                Thread.sleep(200);
                System.out.println("pai vivo");
                System.out.flush();
            }
        } else if (mode.equals("janela")) {
            String java = System.getProperty("java.home") + File.separator + "bin" + File.separator + "java";
            ProcessBuilder builder = new ProcessBuilder(
                    java, "-cp", System.getProperty("java.class.path"), "WardenFakeGame", "janela-filha");
            builder.inheritIO();
            builder.start();
            while (!new File("janela-aberta.txt").isFile()) {
                Thread.sleep(20);
            }
            System.out.println("jogo saindo com a janela aberta");
            System.exit(Integer.parseInt(args[1]));
        } else if (mode.equals("janela-filha")) {
            System.out.println("filho " + pid());
            System.out.flush();
            new FileOutputStream("janela-aberta.txt").close();
            while (!new File("fechar-janela.txt").isFile()) {
                Thread.sleep(100);
                System.out.println("filho vivo");
                System.out.flush();
            }
            System.exit(0);
        } else if (mode.equals("dormir")) {
            System.out.println("filho " + pid());
            System.out.flush();
            while (true) {
                Thread.sleep(200);
                System.out.println("filho vivo");
                System.out.flush();
            }
        } else if (mode.equals("travar")) {
            System.out.println("pronto " + pid());
            System.out.flush();
            long counter = 0;
            while (true) {
                counter++;
                if (counter == Long.MIN_VALUE) {
                    System.out.println(counter);
                }
            }
        } else if (mode.equals("marcadores")) {
            long delay = Long.parseLong(args[1]);
            System.out.println("[main/INFO]: Jogo simulado " + pid() + " carregando");
            System.out.flush();
            Thread.sleep(delay);
            System.out.println("[Render thread/INFO]: Sound engine started");
            System.out.println("[Render thread/INFO]: Created: 1024x1024x4 minecraft:textures/atlas/blocks.png-atlas");
            System.out.flush();
            Thread.sleep(delay / 2);
            System.out.println("[Server thread/INFO]: Jogador[local:E:1] logged in with entity id 1 at (0.5, 64.0, 0.5)");
            System.out.flush();
            byte[] memory = new byte[64 * 1024 * 1024];
            for (int i = 0; i < memory.length; i += 4096) {
                memory[i] = 1;
            }
            while (true) {
                Thread.sleep(200);
                System.out.println("jogo vivo " + memory.length);
                System.out.flush();
            }
        } else if (mode.equals("culpado")) {
            long delay = Long.parseLong(args[1]);
            // Os nomes vão até o primeiro argumento do jogo (--username, --quickPlay…).
            int names = 2;
            while (names < args.length && !args[names].startsWith("--")) {
                names++;
            }
            boolean all = names > 2;
            String[] jars = new File("mods").list();
            for (int i = 2; i < names; i++) {
                boolean found = false;
                for (int j = 0; jars != null && j < jars.length; j++) {
                    if (jars[j].startsWith(args[i])) {
                        found = true;
                    }
                }
                all = all && found;
            }
            System.out.println("[main/INFO]: Jogo simulado " + pid() + " carregando " + (jars == null ? 0 : jars.length) + " mods");
            System.out.flush();
            Thread.sleep(delay);
            System.out.println("[Render thread/INFO]: Sound engine started");
            System.out.println("[Render thread/INFO]: Created: 1024x1024x4 minecraft:textures/atlas/blocks.png-atlas");
            String world = null;
            for (int i = names; i + 1 < args.length; i++) {
                if (args[i].equals("--quickPlaySingleplayer")) {
                    world = args[i + 1];
                }
            }
            if (world != null) {
                File level = new File(new File(new File("saves"), world), "level.dat");
                if (!level.isFile()) {
                    System.out.println("[Render thread/ERROR]: Failed to load level \"" + world + "\"");
                    System.out.println("java.io.FileNotFoundException: saves/" + world + "/level.dat");
                    System.out.flush();
                    System.exit(1);
                }
                BufferedReader reader = new BufferedReader(new InputStreamReader(new FileInputStream(level), "UTF-8"));
                try {
                    System.out.println("[Render thread/INFO]: Mundo de teste: " + reader.readLine());
                } finally {
                    reader.close();
                }
            }
            System.out.println("[Server thread/INFO]: Starting integrated minecraft server version 1.20.1");
            System.out.flush();
            Thread.sleep(delay / 2);
            if (all) {
                System.out.println("[Server thread/ERROR]: Couldn't place player in world");
                System.out.println("java.lang.IllegalStateException: conflito simulado de " + (names - 2) + " mods");
                System.out.println("\tat com.example.culpado.Culpado.entrar(Culpado.java:" + (40 + delay % 7) + ")");
                System.out.flush();
                while (true) {
                    Thread.sleep(1000);
                }
            }
            System.out.println("[Server thread/INFO]: Jogador[local:E:1] logged in with entity id 1 at (0.5, 64.0, 0.5)");
            System.out.println("[Server thread/INFO]: Jogador joined the game");
            System.out.flush();
            while (true) {
                Thread.sleep(200);
                System.out.println("jogo vivo");
                System.out.flush();
                exitIfAsked();
            }
        } else if (mode.equals("args")) {
            for (int i = 1; i < args.length; i++) {
                System.out.println("[" + args[i] + "]");
            }
            System.out.println("propriedade=" + System.getProperty("warden.teste"));
            System.exit(0);
        } else if (mode.equals("sair")) {
            System.exit(Integer.parseInt(args[1]));
        } else if (mode.equals("crash")) {
            File dir = new File("crash-reports");
            dir.mkdirs();
            Writer writer = new OutputStreamWriter(new FileOutputStream(new File(dir, "crash-teste-client.txt")), "UTF-8");
            writer.write("---- Minecraft Crash Report ----\nDescription: Initializing game\n");
            writer.close();
            System.out.println("#@!@# Game crashed! Crash report saved to: crash-reports" + File.separator + "crash-teste-client.txt");
            System.exit(-1);
        } else if (mode.equals("crash-npe")) {
            long n = (System.nanoTime() / 1000L) % 9000L + Long.parseLong(pid()) % 1000L;
            File dir = new File("crash-reports");
            dir.mkdirs();
            String name = "crash-npe-" + pid() + "-client.txt";
            Writer writer = new OutputStreamWriter(new FileOutputStream(new File(dir, name)), "UTF-8");
            writer.write("---- Minecraft Crash Report ----\n"
                    + "// Who set us up the TNT?\n\n"
                    + "Time: 2026-10-13 12:" + (n % 60) + ":" + (n % 59) + "\n"
                    + "Description: Ticking entity\n\n"
                    + "java.lang.NullPointerException: Cannot invoke \"Object.hashCode()\" because \"<local" + (n % 7) + ">\" is null\n"
                    + "\tat com.example.meumod.EntityTicker.tick(EntityTicker.java:" + (40 + n) + ") ~[meumod-1.0.jar%23" + (100 + n) + "!/:?]\n"
                    + "\tat net.minecraft.world.level.Level.guardEntityTick(Level.java:" + (500 + n) + ") ~[client-1.20.1-srg.jar%23185!/:?]\n\n"
                    + "-- Entity being ticked --\n"
                    + "Details:\n"
                    + "\tEntity Type: meumod:golem (com.example.meumod.Golem)\n"
                    + "\tEntity's Exact location: " + (n * 3) + ".50, 64.00, -" + n + ".25\n");
            writer.close();
            System.out.println("#@!@# Game crashed! Crash report saved to: crash-reports" + File.separator + name);
            System.exit(-1);
        } else if (mode.equals("conectar")) {
            joinServer(args, -1);
        } else if (mode.equals("entrar-servidor")) {
            joinServer(args, Long.parseLong(args[1]));
        } else if (mode.equals("uuid")) {
            for (int i = 1; i < args.length; i++) {
                UUID uuid = UUID.nameUUIDFromBytes(("OfflinePlayer:" + args[i]).getBytes("UTF-8"));
                System.out.println(args[i] + "=" + uuid);
            }
            System.exit(0);
        } else {
            System.err.println("modo desconhecido: " + mode);
            System.exit(2);
        }
    }
}
