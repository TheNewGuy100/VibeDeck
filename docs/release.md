# Fluxo de release e atualização

Estado: **proposta para revisão**. Nada disto está implementado além do que já existe em `.github/workflows/ci.yml` e `.github/workflows/release.yml` (versão, builds e rascunho de release). O auto updater ainda não tem chaves nem código.

## Objetivo

Uma tag `vX.Y.Z` (ou `vX.Y.Z-beta.N`) gera os instaladores de desktop (NSIS) e Android (APK assinado) em uma release do GitHub, com testes antes dos builds. Desktop atualiza sozinho pelo updater; Android avisa e abre a página da release.

## 1. Detector de tag

- Gatilho: `push` com tag `v*.*.*`, mais `workflow_dispatch` para testes manuais (sem publicar).
- Lê a versão da tag e confere com `package.json`, `src-tauri/tauri.conf.json` e `src-tauri/Cargo.toml` (o job `check-version` já faz isso).
- Classifica o canal:
  - tag com sufixo (`-beta.N`, `-rc.N`) → **pré-lançamento**;
  - tag sem sufixo → **estável**.
- Saídas do job: `version`, `channel`, `prerelease` (true/false).

## 2. Orquestrador (`release.yml`)

Ordem dos jobs:

1. `detect` — tag, versão e canal.
2. `ci` — reutiliza `ci.yml` (`npm test`, `npm run build`, `cargo test --lib`). Se falhar, nada abaixo roda.
3. `desktop` e `android` em paralelo — builds NSIS e APK assinado. Os artefatos sobem como artefatos do workflow.
4. `manifest` — só quando o updater existir: gera `latest.json` com a versão, as URLs e as assinaturas do instalador desktop.
5. `publish` — cria a release com todos os arquivos.

Regras:

- Pré-lançamento: release marcada como pré-lançamento; **não** altera o `latest.json` estável.
- Estável: release publicada e `latest.json` atualizado.
- Hoje o `publish` cria **rascunho** (`gh release create --draft`). O endereço `releases/latest/download/latest.json` só aponta para releases publicadas, então o updater só funciona depois de publicar. Decisão pendente: manter rascunho com publicação manual ou publicar direto no estável.

## 3. Testes

Hoje: `npm test`, `npm run build`, `cargo test --lib`.

Depois (job separado, depois dos builds):

- **Fumaça no Android:** instalar o APK em um emulador ou na TV, abrir o app e conferir no logcat se não há crash (`FATAL`, `AndroidRuntime`).
- **Fumaça no desktop:** abrir o instalador silenciosamente e conferir se o processo sobe.

Esses testes exigem um dispositivo ou emulador disponível no CI, então podem começar como execução manual antes de virar automáticos.

## 4. Cliente (depois da chave)

- Ao abrir, o app consulta o `latest.json` e compara a versão com a instalada.
- Desktop: mostra o aviso, baixa e instala com o `tauri-plugin-updater`.
- Android: mostra o aviso e abre a página da release. Não instala sozinho (o plugin não atualiza APK).
- Pré-lançamento não é oferecido a usuários estáveis.

## Pendências

- [ ] Decidir: rascunho com publicação manual ou publicação direta no estável.
- [ ] Decidir: beta oferece atualização automática? (proposta: não, só estável).
- [ ] Gerar o par de chaves do updater (pública no app; privada como segredo no GitHub). Não guardar a privada no repositório.
- [ ] Criar o job `detect` e o gate de testes no `release.yml`.
- [ ] Criar o `latest.json` e o job `manifest`.
- [ ] Testes de fumaça no Android e no desktop.
- [ ] Verificação do fluxo com uma tag de teste em pré-lançamento.
