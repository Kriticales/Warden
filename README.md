<p align="center">
  <img src="docs/imagens/banner.png" alt="Warden: crie, teste, conserte e publique modpacks de Minecraft, do primeiro mod até a versão que seus amigos jogam." width="100%">
</p>

<p align="center">
  <a href="https://github.com/Kriticales/Warden/releases/latest"><img alt="Última versão" src="https://img.shields.io/github/v/release/Kriticales/Warden?label=vers%C3%A3o&labelColor=0a1a21&color=0a8f9a"></a>
  <a href="https://github.com/Kriticales/Warden/actions/workflows/ci.yml"><img alt="Situação dos testes" src="https://img.shields.io/github/actions/workflow/status/Kriticales/Warden/ci.yml?branch=main&label=testes&labelColor=0a1a21"></a>
  <img alt="Windows 11" src="https://img.shields.io/badge/Windows-11-0a8f9a?labelColor=0a1a21">
  <img alt="Minecraft 1.7.10 ou mais novo" src="https://img.shields.io/badge/Minecraft-1.7.10%20ou%20mais%20novo-0a8f9a?labelColor=0a1a21">
</p>

O Warden é um aplicativo para Windows que cuida do caminho inteiro de quem monta modpacks: escolher os mods, ajustar as configurações, abrir o jogo para testar, descobrir por que ele travou, guardar versões e entregar o pack aos jogadores.

O pack é uma pasta comum no formato [packwiz](https://packwiz.infra.link/). Ele não fica preso ao Warden: qualquer ferramenta que lê packwiz abre o mesmo pack.

<p align="center">
  <a href="https://github.com/Kriticales/Warden/releases/latest"><b>Baixar a última versão</b></a>
  &nbsp;·&nbsp; <a href="docs/versoes/">O que mudou em cada versão</a>
  &nbsp;·&nbsp; <a href="docs/DESENVOLVIMENTO.md">Rodar a partir do código</a>
</p>

![Lista de mods de um pack de demonstração, com lado, versão e fonte de cada mod](docs/imagens/mods.png)

## O que ele faz

### Monta o pack

Uma busca só para o Modrinth e a CurseForge, mais arquivos do computador e links. Antes de gravar, o Warden mostra em árvore tudo o que vai entrar e por quê: o que você escolheu, as dependências de cada mod e o que é comum a vários. Só entra arquivo da versão do Minecraft e do loader certos, e o mesmo mod não entra duas vezes.

![Tela Adicionar ao pack, com os resultados em cartões e os filtros ao lado](docs/imagens/adicionar.png)

### Testa de verdade

**Testar** abre o Minecraft numa instância separada, com o Java certo baixado sozinho, enquanto o Warden mostra o console, a memória e os tempos ao vivo. O que o jogo gerar fica na instância; quando ele fecha, você escolhe o que do teste vai para o pack. Também dá para testar com servidor local e do jeito que o jogador recebe.

### Mostra o que está errado

Dependência faltando, mod do lado errado, versões que não combinam, travamentos agrupados pela causa e uma nota de saúde que diz o que tirou cada ponto. Se nada explica o problema, a **busca do culpado** testa metades do pack sozinha até achar o mod, ou a dupla de mods, que causa a falha.

![Tela Problemas, com os avisos do pack e a nota de saúde](docs/imagens/problemas.png)

### Edita as configs sem medo

Formulário ou texto, com o arquivo do pack e o do último teste lado a lado. Suas preferências pessoais, como teclas e brilho, voltam em todo teste e nunca vão para os jogadores.

![Tela Configs, com a lista de arquivos, o editor de texto e os detalhes](docs/imagens/configs.png)

### Guarda versões e entrega

**Salvar versão** guarda o pack inteiro com a lista do que mudou, e dá para voltar a qualquer versão. Para entregar, exporte como packwiz, `.mrpack` ou zip da CurseForge, ou publique no GitHub: os jogadores recebem as atualizações pelo link do pack ao abrir o jogo.

![Tela Histórico, com as versões salvas e o que mudou em cada uma](docs/imagens/historico.png)

### Responde perguntas sobre o pack

O **Sensor Sculk** lê os registros e a lista de mods e explica o problema citando de onde tirou cada conclusão. Usa a sua chave do Gemini, da OpenAI ou do Claude. Ele só lê o que você autorizou na conversa, tudo o que foi enviado fica à vista, e nada muda no pack sem você clicar em **Aplicar**.

## Compatibilidade

| | |
|---|---|
| **Sistema** | Windows 11, 64 bits |
| **Minecraft** | da 1.7.10 até a mais nova |
| **Loaders** | Forge, NeoForge (1.20.1 em diante) e Fabric (1.14 em diante) |
| **Abre e importa** | packwiz, `.mrpack`, zip da CurseForge e instâncias do Prism, do MultiMC e do app da CurseForge |
| **Exporta** | packwiz, `.mrpack` e zip da CurseForge |
| **Idioma** | português do Brasil |

## Instalar

1. Baixe o `Warden_<versão>_x64-setup.exe` na página da [última versão](https://github.com/Kriticales/Warden/releases/latest).
2. Abra o arquivo. O instalador não tem assinatura digital, então o Windows pode mostrar **"O Windows protegeu o computador"**: clique em **Mais informações** e em **Executar assim mesmo**. Para conferir o arquivo antes, compare o SHA-256 dele com o das notas da versão.
3. Para buscar na CurseForge ou usar o Sensor Sculk, cadastre as suas chaves em **Configurações → Chaves e contas**. O Modrinth funciona sem chave.

Uma versão nova se instala por cima da antiga, e os packs, as configurações e as chaves continuam no lugar. O jogo abre só em perfil offline, para testar o pack.

## Privacidade

- Sem telemetria, sem anúncios e sem conta do Warden.
- As chaves ficam no Cofre do Windows, nunca em arquivo.
- A internet é usada para buscar e baixar mods, o jogo e o Java, e para o que você mandar publicar ou perguntar à IA.

## Desenvolvimento

Tauri 2, com o núcleo em Rust e a interface em React e TypeScript. O preparo do computador, os comandos e a estrutura das pastas estão em [docs/DESENVOLVIMENTO.md](docs/DESENVOLVIMENTO.md).

| Documento | O que tem |
|---|---|
| [Especificação](docs/SPEC.md) | o que o app faz, tela por tela |
| [Arquitetura](docs/ARCHITECTURE.md) | as partes do código e como conversam |
| [Qualidade](docs/QUALITY.md) | padrão de código, testes e textos |
| [Decisões](docs/decisions/README.md) | por que cada escolha foi feita |
| [Plano](docs/ROADMAP.md) | o que já foi feito e o que vem depois |
| [Terceiros](THIRD_PARTY.md) | bibliotecas usadas e as licenças delas |

## Avisos

O Warden é um projeto pessoal, sem licença pública de uso.

Não é um produto oficial do Minecraft. Não é aprovado pela Mojang ou pela Microsoft nem associado a elas.
