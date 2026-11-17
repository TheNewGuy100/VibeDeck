# VibeDeck — regras obrigatórias

## Leitura por tarefa

- Começar pelo [índice da documentação](docs/README.md) e pela [arquitetura](docs/architecture.md).
- Reprodução/YouTube Music: ler [playback](docs/playback.md), [investigação ativa](docs/investigation.md) e [validação](docs/validation.md).
- UI: ler e manter em contexto os [contratos visuais e de acessibilidade](docs/ui.md).
- Decisões arquiteturais: [registro de decisões](docs/decisions.md).
- Atualizar o documento responsável junto da mudança, sem duplicar histórico. `YOUTUBE-MUSIC-API.md` é apenas um redirecionamento.

## Produto

Cliente pessoal leve: Tauri 2, Rust, Vue 3/TypeScript e Vite, não React.
Baixo consumo de RAM/CPU é requisito. Preservar separação entre protocolo,
decoder/output e coordenação do player. Destino arquitetural: SABR/UMP e seek
nativos, sem brokers no playback; ver decisões D-001 e D-002.

## Segurança e evidência

- Innertube/UMP/SABR são interfaces internas instáveis, não APIs públicas. Considerar termos/restrições do serviço.
- Não registrar/exportar/fixturear cookies, tokens, assinaturas, API keys, visitorData, IDs de conta/faixa/playlist, IPs, URLs completas, queries privadas ou corpos crus. Contexto e bytes de mídia só transitam em memória no pipeline; não são documentação/logs. O catálogo funcional não deve virar fonte de dumps.
- Logs/diagnósticos: allowlist de etapa, categoria fixa, correlação por ativação, status, contagens, tempos e metadados numéricos limitados. Erros crus do provedor/reqwest podem conter URLs; não propagá-los para logs.
- Ferramentas de observação (formato de request, trace do navegador, logpoints, cache do player) só emitem projeção sanitizada e seguem a [D-006](docs/decisions.md): sem valores, sem URLs completas, cache local do script público fora do projeto.
- Diferenciar leitura de código, fixture sintética, observação do browser e validação nativa audível. HTTP 200/build/parser bem-sucedido não prova som, faixa completa ou seek.
- Testes e requests autenticados de leitura são permitidos (listar, abrir, buscar, tocar uma faixa para validar ou medir), com saída sanitizada. Isso inclui leituras que deixam rastro de uso na conta, como `search` no histórico. Não executar ações destrutivas ou mutáveis: escrever, editar, apagar, curtir, reordenar ou importar em playlists, biblioteca ou conta, nem qualquer ação que altere dados do usuário ou do serviço.
- Não alterar playlists existentes. Teste de escrita só com autorização atual, playlist temporária única, reversão e verificação da exclusão. Autorização histórica não é permissão contínua.
- Não contornar CSP/X-Frame-Options; a página completa do YouTube Music não pode ser usada como iframe genérico.
- Preservar mudanças alheias. Não restaurar arquivos excluídos nem apagar trabalho não relacionado para “limpar” o repo. Não fazer commit automaticamente.

## GitNexus — obrigatório ao alterar código

- Usar query por conceito para explorar fluxos e context para callers/callees, em vez de começar por grep de código desconhecido.
- **Antes de editar qualquer função/classe/método:** executar impact upstream do símbolo, comunicar callers/processos/risco; avisar antes de seguir se HIGH/CRITICAL.
- Índice avisou stale: `npx gitnexus analyze` antes de usá-lo.
- Rename usa ferramenta semântica, nunca find/replace. Antes de commit, executar detect_changes e conferir escopo/fluxos esperados.
- Recursos: `gitnexus://repo/VibeDeck/context`, `/clusters`, `/processes`, `/process/{name}`. Skills locais em `.claude/skills/gitnexus/`; contagens do índice mudam e não são contrato.

## Entrega

Seguir os procedimentos de [validação](docs/validation.md). Registrar o que foi
executado agora sem herdar resultados históricos. Mudanças somente documentais
exigem checagem de links/arquivos e diff, não requests nem playback.

<!-- gitnexus:start -->
# GitNexus — Code Intelligence

This project is indexed by GitNexus as **VibeDeck** (8202 symbols, 21934 relationships, 651 execution flows).

> Index stale? Run `node .gitnexus/run.cjs analyze --index-only` from the project root — it auto-selects an available runner. No `.gitnexus/run.cjs` yet? Bootstrap with `npx`, `bunx`, or `pnpm dlx` — e.g. `bunx gitnexus@latest analyze` (npm 11 npx crash; #1939).

## Always Do

- **MUST run impact before editing.** Use `impact({target: "symbolName", direction: "upstream"})` or `node .gitnexus/run.cjs impact "symbolName" --direction upstream --repo .`; report callers, processes, and risk. Never substitute grep for graph analysis.
- **MUST analyze graph changes before committing.** Use `detect_changes({scope: "all"})` (MCP) or `node .gitnexus/run.cjs detect-changes --scope all --repo .` (CLI fallback). `partial: true` or `truncated: true` is not a clean check — a zero means unseen, not unaffected; re-run it. For regression review: `detect_changes({scope: "compare", base_ref: "main"})` or `node .gitnexus/run.cjs detect-changes --scope compare --base-ref "main" --repo .`.
- MUST warn on HIGH/CRITICAL `risk` pre-edit; never use `riskSharedAxes` to waive a HIGH/CRITICAL `risk` warning. Compare File/symbol: MCP File omits axes; Graph-RAG expands File.
- **MUST treat `risk: UNKNOWN` as unresolved, not as low.** An empty caller set is not evidence the symbol is unused — it can also mean the callers are not resolvable by the index (plain-object property access, dynamic dispatch, cross-language calls). `impact` pairs `UNKNOWN` with a `riskNote` saying so. Confirm with a text search before treating the symbol as safe to change or delete; do not proceed on the strength of a zero.
- **MUST use `query({search_query: "concept"})` for concepts/flows, `context({name: "symbolName"})` for a named symbol, or `impact` for blast radius, on read-only callers, dependencies, imports, or execution flow.** Graph first; text search only for empty/`UNKNOWN`/literals.
- For security review, `explain({target: "fileOrSymbol"})` lists taint findings (source→sink flows; needs `analyze --pdg`).

## Never Do

- NEVER edit a function, class, or method before MCP/CLI impact analysis.
- NEVER ignore HIGH or CRITICAL risk warnings from impact analysis, and never read `UNKNOWN` as an all-clear — it means the walk could not answer, which is the one verdict that requires confirming by other means.
- NEVER rename symbols with find-and-replace — use `rename` which understands the call graph.
- NEVER commit before MCP/CLI graph change analysis.

## Resources

| Resource | Use for |
| --- | --- |
| `gitnexus://repo/VibeDeck/context` | Codebase overview, check index freshness |
| `gitnexus://repo/VibeDeck/clusters` | All functional areas |
| `gitnexus://repo/VibeDeck/processes` | All execution flows |
| `gitnexus://repo/VibeDeck/process/{name}` | Step-by-step execution trace |

## CLI

| Task | Read this skill file |
| --- | --- |
| Understand architecture / "How does X work?" | `.claude/skills/gitnexus-exploring/SKILL.md` |
| Blast radius / "What breaks if I change X?" | `.claude/skills/gitnexus-impact-analysis/SKILL.md` |
| Trace bugs / "Why is X failing?" | `.claude/skills/gitnexus-debugging/SKILL.md` |
| Rename / extract / split / refactor | `.claude/skills/gitnexus-refactoring/SKILL.md` |
| Tools, resources, schema reference | `.claude/skills/gitnexus-guide/SKILL.md` |
| Index, status, clean, wiki CLI commands | `.claude/skills/gitnexus-cli/SKILL.md` |

<!-- gitnexus:end -->
