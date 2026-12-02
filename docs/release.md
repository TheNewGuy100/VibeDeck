# Fluxo de release e atualização

Estado: **verificado de ponta a ponta em 2026-12-01** (beta.2 → beta.3): Windows, celular Android e Google TV detectaram e atualizaram. A busca periódica e a reabertura no Android ainda não foram testadas em aparelhos.

## Publicar uma versão

1. Atualizar a versão em `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json`, incluindo `bundle.android.versionCode`. `node scripts/release-version.mjs` confere os quatro e informa o código esperado.
2. Enviar a tag `vX.Y.Z`, `vX.Y.Z-beta.N` ou `vX.Y.Z-rc.N`. O `release.yml` confere as versões, roda o `ci.yml` e só então gera os builds, assina os dois instaladores e cria um **rascunho** de release (pré-lançamento quando há sufixo).
3. Revisar o rascunho e publicar. A publicação dispara o `update-channels.yml`, e só então os apps ficam sabendo da versão.

A execução manual do `release.yml` (sem tag) roda testes e builds, sem assinar nem criar release.

### Código de versão do Android

`major*1000000 + minor*10000 + patch*100 + estágio`, com `beta.N` = N (1 a 49), `rc.N` = 50+N (N até 48) e estável = 99. Exemplo: `0.1.0-beta.2` é `10002`. Os primeiros betas usaram `1000`, então a numeração nova instala por cima deles.

## Canais

Os arquivos `beta.json` e `stable.json` são anexos de um pré-lançamento fixo chamado `update-channels`, criado pelo workflow na primeira publicação. Não é uma versão do app e não deve ser apagado.

- Um beta publicado atualiza só o `beta.json`. Uma estável atualiza os dois.
- Um canal nunca volta para uma versão anterior.
- O app com sufixo na versão lê o canal beta; sem sufixo, o estável.
- Para **retirar uma versão**: Actions > Update channels > Run workflow, informando a versão. Os apps descartam o download dela e deixam de oferecê-la. Quem já instalou não volta sozinho: publique uma versão maior com a correção.

## No app

Um único gerenciador no Rust (`src-tauri/src/updates/`) verifica, baixa, instala e apaga. Roda uma operação por vez, e uma trava (`updates.lock`) impede que uma segunda cópia do app mexa na pasta.

- Verifica cerca de 8 s depois de abrir, ao voltar para o app se a última tentativa tem 1 h ou mais, a cada 6 h com ele aberto (o relógio é olhado a cada 10 min) e quando a pessoa pede nas configurações.
- Baixa sozinho para `<dados locais do app>/updates/`, exceto em rede com limite de dados (detectada só no Android) ou com o download automático desligado. Nesses casos, oferece o botão de baixar.
- **Nunca instala sozinho.** O aviso tem "Atualizar agora" e "Depois" (que vale até o app ser aberto de novo).
- Ao confirmar, consulta o canal outra vez: se saiu uma versão mais nova, baixa e instala essa. Sem internet, instala a que já está pronta.
- Windows: abre o instalador NSIS com `/P /R /UPDATE` (os mesmos parâmetros do atualizador do Tauri) e fecha o app.
- Android: entrega o APK ao `PackageInstaller` (`UpdateControlPlugin`). Na primeira vez é preciso permitir que o VibeDeck instale apps.
- Reabertura no Android (`AfterUpdate.kt`): antes de pedir a instalação fica uma marca (vale 30 min; some se a instalação falhar). Na versão nova, `MY_PACKAGE_REPLACED` publica a notificação "VibeDeck atualizado — toque para abrir" (se permitidas) e tenta abrir a tela, que a remove. O Android 10+ pode bloquear a abertura sem avisar; na TV a notificação pode não ajudar. O Windows já reabre.
- Builds de teste (debug) nunca se atualizam.
- No Android, o build de teste é **outro app** ("VibeDeck Dev", `com.vibedeck.desktop.dev`): instala ao lado do publicado, com login e dados próprios. O sufixo vem de `bundle.android.debugApplicationIdSuffix` no `tauri.conf.json` (a CLI mantém a linha no `build.gradle.kts`) e o nome, de `app/src/debug/res`. Ícone e banner da TV são os mesmos. Verificado no APK em 2026-12-01; a instalação lado a lado em um aparelho ainda não foi testada.
- No desktop, `npm run tauri:debug` também é **outro app** ("VibeDeck Dev", `com.vibedeck.desktop.dev`): `scripts/tauri.dev.conf.json` é mesclado sobre o `tauri.conf.json` e muda só o identificador e o título da janela (`scripts/dev-config.test.mjs` vigia isso). Dados, login e a pasta do WebView2 ficam em `%LOCALAPPDATA%\com.vibedeck.desktop.dev` e `%APPDATA%\com.vibedeck.desktop.dev`, o que inclui o `vibedeck.log` do teste; o app instalado não os vê. `npm run dev:clean` lista essas pastas e `-Apply` as remove (com o app de teste fechado); no Android, `adb uninstall com.vibedeck.desktop.dev`. Os caches públicos em `%LOCALAPPDATA%\VibeDeck` (script do player, solver) continuam compartilhados. A detecção de duas cópias abertas deve olhar o caminho do executável, não o nome nem o título.
- **Uma cópia por identificador no desktop** (`tauri-plugin-single-instance`, registrado primeiro em `run`, fora do Android): abrir o app de novo só traz a janela da primeira para a frente. O de teste tem outro identificador, então abre ao lado do instalado. Verificado em 2026-12-01 com o build de teste (a segunda cópia terminou com código 0 e ficou uma só); **não** verificado com o instalado, com a janela minimizada, nem durante uma atualização. O plugin está em `~2.4.5` de propósito: da 2.5.0 em diante ele exige Tauri 2.13, que traz wry e webview2-com 0.39, e o `youtube_cookie_bridge.rs` usa o 0.38 (a atualização precisa ser feita junto). Um app instalado de uma versão **anterior** a esta não tem a trava e segue podendo abrir duas cópias.

Não usamos o `tauri-plugin-updater`: o instalador fica guardado para depois (inclusive sem internet) e o mesmo caminho serve ao Android. A assinatura é a mesma do Tauri (`tauri signer`, minisign).

### Pasta `updates`

Em repouso, no máximo um instalador verificado e o `pending.json`. A limpeza roda ao abrir, sem precisar de internet, e apaga:

- versão igual ou anterior à instalada (é assim que o instalador usado some, quando o app abre já na versão nova);
- `.part` abandonado, arquivo sem registro e registro sem arquivo;
- tamanho ou assinatura que não conferem.

Uma versão mais nova é baixada como `.part`, verificada e registrada; só depois a anterior é apagada. Falha de download, de espaço ou de verificação mantém a anterior. Falha na consulta ao canal não apaga nada, e um canal desatualizado também não: só a lista de versões retiradas.

O que torna um instalador confiável é a assinatura minisign, cujo comentário assinado traz o nome do arquivo (com a versão): um instalador antigo, mesmo assinado, não passa por versão nova. O app só baixa de `github.com/TheNewGuy100/VibeDeck/releases/download/`.

## Chave do atualizador (uma vez)

É separada da chave de assinatura do Android. Gere no seu terminal, **fora do repositório**, com senha:

```powershell
npx tauri signer generate -w F:\Projetos\VibeDeck-release-keys\vibedeck-updater.key
```

- Copie a **pública** (`vibedeck-updater.key.pub`) para `src-tauri/update-key.pub`. Ela pode ir para o repositório.
- Cadastre os segredos com `--body` (o pipe do PowerShell 5.1 altera o conteúdo):

```powershell
gh secret set TAURI_SIGNING_PRIVATE_KEY --body (Get-Content -Raw F:\Projetos\VibeDeck-release-keys\vibedeck-updater.key)
```

```powershell
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```

- A chave privada e a senha não vão para o repositório nem para o chat. Faça backup fora da máquina: se forem perdidas, os apps instalados deixam de aceitar atualizações e precisam ser reinstalados manualmente.

## Pendências

- [x] Gerar a chave e cadastrar os segredos.
- [x] Atualização real entre duas versões publicadas: Windows, celular e Google TV.
- [x] O app reabre depois da instalação no Windows.
- [ ] **Próxima beta, login no Android (celular e TV):** a tela de login se fecha sozinha ao terminar; a conta aparece conectada sem pedir novo login; "Trocar conta" deixa escolher (não fecha de imediato com a conta antiga); a verificação em duas etapas funciona, mesmo saindo para outro app.
- [ ] **Próxima release:** busca ao voltar e periódica; reabertura e notificação no celular e na TV (a atualização precisa partir de uma versão que já tenha o código, ou seja, vale da seguinte em diante). O `AfterUpdateTest` passou em 2026-12-01, rodado direto com o JUnit que acompanha o Gradle (a tarefa de teste do Gradle ainda não resolve o JUnit sem baixar).
- [ ] Testes de fumaça automáticos dos instaladores.
- [ ] Detectar rede com limite de dados no Windows.
