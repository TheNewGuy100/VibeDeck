# Decisões

Consolidadas em 2026-10-21 a partir das regras existentes. [Índice](README.md).
As decisões D-001 a D-004 foram consolidadas de regras existentes.

## D-001 — Áudio próprio e cliente leve

- **Estado:** aceita.
- **Contexto:** baixo consumo de RAM/CPU e controle do pipeline são requisitos.
- **Decisão:** manter saída nativa Symphonia → PCM → CPAL, separada do protocolo do provedor.
- **Consequência:** não acoplar decoder/output a cookies, Innertube ou decipher.
- **Revisão:** somente com nova decisão explícita sobre requisitos e medidas de consumo.

## D-002 — SABR nativo como destino; relay como transição

- **Estado:** aceita; substituto ainda experimental.
- **Contexto:** relay funciona, mas a página ainda controla entrega e scheduling.
- **Decisão:** eliminar brokers/WebViews do playback e implementar scheduling/seek em Rust.
- **Consequência:** preservar fallback até validar áudio, continuidade, pausa, troca, fim, seek e expiração. Eventual atestação fora do playback é hipótese, não arquitetura implementada.
- **Revisão:** mediante evidência dos gates e decisão explícita; sucesso de parser/build não basta.

## D-003 — Protobuf/base64 manuais no experimento SABR

- **Estado:** adotada no experimento.
- **Contexto:** bootstrap e protocolo ainda em investigação.
- **Decisão:** helpers manuais, sem `prost-build`/`protoc`.
- **Consequência:** manter testes sintéticos e limites de parsing; não confundir schema reverso com contrato oficial.
- **Revisão:** quando manutenção/compatibilidade exigir avaliar outra abordagem.

## D-004 — Documentação por responsabilidade

- **Estado:** aceita em 2026-10-21.
- **Contexto:** regras, cronologia e evidências repetidas geravam contradições.
- **Decisão:** um dono por informação, navegação pelo [índice](README.md), redirecionamento do guia antigo.
- **Consequência:** atualizar páginas existentes, sem acumular relatórios por sessão.
- **Revisão:** dividir uma página somente quando houver uma responsabilidade independente clara.

## D-005 — Snapshot com escopo; legado exige recaptura

- **Estado:** implementada em 2026-10-21, validação apenas offline.
- **Contexto:** o header legado perdeu domínio/path/validade; sua migração automática ampliaria escopos ou inventaria validade.
- **Decisão:** persistir snapshot v2 protegido, respeitar escopo/expiração e rejeitar uso do legado sem reescrevê-lo. Recuperação exige captura interativa, nunca automática.
- **Consequência:** uma sessão antiga deixa de ser considerada disponível até nova captura; o fallback de playback continua no código, mas também exige snapshot aceito. Detalhes na [arquitetura](architecture.md).
- **Revisão:** somente com fonte confiável de metadados e validação nativa da captura/restauração, sem deduzir escopo de nome/valor.

## D-006 — Observação sanitizada e cache local do player

- **Estado:** aceita em 2026-10-22; implementada e testada offline, sem execução contra o provedor.
- **Contexto:** a engenharia reversa dependia de leitura estática de um script ofuscado e de tentativas contadas que perdiam informação (categoria de status, forma da request). Faltava um oráculo da request real do navegador e uma fonte local para iterar sem voltar ao navegador a cada hipótese.
- **Decisão:** (1) o formato sanitizado de uma request (nomes de parâmetros, números de campo do protobuf, tipos de fio, classes de tamanho) é gerado igual no Rust e no JS, para comparar nativo e navegador; (2) toda tentativa contada devolve a projeção máxima mesmo na falha, e hipóteses viram parâmetros do IPC de debug (`allowRawN`, `dryRun`) em vez de edições de código; (3) rastreio dinâmico usa logpoints por CDP, com expressões restritas e saída revalidada contra um vocabulário fixo; (4) o script **público** do player pode ficar em cache local fora do projeto, com validade de 24 h e até 3 revisões.
- **Consequência:** nenhuma ferramenta emite valores, tokens, URLs completas nem trechos de fonte. O cache não é cofre e não criptografa: jamais recebe cookies, tokens ou respostas de API, e é recusado se cair dentro do projeto. A regra de descartar fontes continua valendo para qualquer dado privado e para o repositório.
- **Revisão:** se o cache ou as expressões de logpoint criarem risco real, ou se o provedor passar a tratar o script como não público.

## D-007 — SABR nativo sem PO token por ora; relay como rede de segurança

- **Estado:** aceita em 2026-10-22; só projeto, nada implementado.
- **Contexto:** o player real manda um token de 85 bytes por faixa no `StreamerContext`. O app não o produz, e produzi-lo fora de um navegador real contornaria a verificação anti-bot do provedor, o que o projeto não faz. Nas tentativas sem token, 1 de 3 recebeu mídia e 2 receberam 401/403 na primeira request, com causa não isolada. Pela referência pública (`SabrStream`), a falta do token aparece como estado de proteção da resposta, com limite de rejeições, e não necessariamente como corte imediato.
- **Decisão:** projetar o agendador nativo para operar sem token, tratar como sinais de degradação o 401/403, o estado de proteção diferente de OK, o travamento e a expiração, e cair para o relay quando eles persistirem. Deixar um ponto de extensão (`TokenSource` opcional, hoje ausente) sem implementação. Nenhum minter, emulador de navegador ou script de terceiros que simule um navegador entra no app.
- **Consequência:** o relay (WebView real, áudio nativo) continua sendo o caminho padrão até os gates de D-002. Se a medição mostrar que o token é necessário, a fonte dele só pode ser o player genuíno, e isso exige nova decisão e revisão de desenho.
- **Revisão:** quando a medição de sessões (taxa de aceitação da rodada 0, estados de proteção, sobrevivência a 6 rodadas e seek) existir, ou se o provedor mudar o comportamento.

## D-008 — Android e TV são metas; relay não é plano B delas

- **Estado:** aceita (2026-11-05, pedido do usuário).
- **Contexto:** o relay depende de WebView2 (captura de resposta, Windows) e de WebView escondido tocando. Não há equivalente para ler corpo de POST no Android/iOS, e várias TVs não têm WebView utilizável.
- **Decisão:** o destino é o cliente SABR nativo em Rust para Windows, Android e TV. Relay continua só como fallback no Windows.
- **Consequência:** fonte de token fica restrita a: (a) cliente sem exigência, se a conta permitir (teste do `tv` autenticado, Premium); (b) WebView genuíno só para gerar o token no Android (sem capturar tráfego); (c) TV sem WebView depende de (a). Nenhum emulador de navegador (ver D-007).
- **Revisão:** após o teste do `tv` autenticado e a checagem de Premium.

## D-009 — Suportar os dois modos de entrega: faixa de bytes (UMP) e SABR completo

- **Estado:** aceita (2026-11-05, acordo com o usuário); só projeto.
- **Contexto:** o player web de 22/10 usava SABR completo (corpo com `StreamerContext`, token de 85 bytes); o de 05/11 usa só UMP por faixa de bytes (corpo de 2 bytes, `pot`, `sig`, `n` na URL) em áudio e vídeo, 60 de 60 POSTs. O servidor anuncia os dois. A causa da troca é desconhecida (revisão, experimento ou conta).
- **Decisão:** o motor nativo terá uma camada comum (URL válida, separação de partes UMP, decodificação) e dois agendadores: por faixa de bytes (caminho principal, testável ao vivo hoje) e SABR completo (alternativa, testada por fixtures offline e sentinela de modo). A escolha do modo vem do que o player real faz e do que a resposta `/player` oferece, com queda para o outro modo. O relay (WebView2) não é fallback geral: não existe em Android e TV (D-008); fica só como ponte opcional no Windows até os gates da D-002.
- **Consequência:** manter `session-observe.cjs` como sentinela para notar quando o player voltar ao SABR e gravar uma sessão nova; a fonte do token (`pot`/campo 2) segue a restrição da D-007/D-008.
- **Revisão:** após o teste de um pedido por faixa de bytes sem `pot` e a próxima observação de SABR.

### D-009, andamento (2026-11-05)

O modo por faixa de bytes está implementado e integrado como caminho principal atrás da feature `native-range-playback` (módulos `native_range` e `native_range_session`, comandos `play_youtube_audio_native_range` e `is_native_range_available`, seek via `seek_audio`). A interface o tenta primeiro e cai
no relay se ele não iniciar. O SABR completo continua sem implementação de produção (só sondas de depuração). Android e TV ainda não foram exercitados: o caminho nativo não usa WebView, mas o motor de áudio e a saída (cpal/Symphonia) precisam de revisão por plataforma.

## D-011 — Bibliotecas locais gerenciadas e favoritos globais

- **Estado:** aceita (2026-11-06, acordo com o usuário); só projeto, sem implementação.
- **Contexto:** o catálogo local (`local_library`, versão 1) só importa para uma playlist por nome e remove faixa; não há criar, renomear ou excluir biblioteca. Favoritos são uma lista em memória no `App.vue` (`favoriteTracks`), sem persistência e misturando fontes.
- **Decisão:**
  - **Bibliotecas locais:** catálogo v2 com criar, renomear, excluir e mover faixa. Importar uma pasta cria uma biblioteca com o nome da pasta; arquivos soltos entram na biblioteca escolhida. Tudo é copiado para o domínio do app (pasta gerenciada), com deduplicação por hash.
  - **Exclusão:** excluir uma biblioteca remove só ela e suas referências. O arquivo físico só é apagado quando nenhuma biblioteca nem favorito o usa, em limpeza confirmada que mostra o espaço liberado.
  - **Favoritos:** um flag por faixa, guardado como referência (fonte + id) num arquivo nativo. Global é todas; Local e cada fornecedor são filtros da mesma lista. Favoritar não escreve na conta do YouTube.
- **Consequência:** a interface deixa de ter a lista especial `favorites`; as visões Global, Local e por fornecedor são derivadas. Migração do catálogo v1 para v2 preserva arquivos e faz backup.
- **Revisão:** após a fase 1 (catálogo v2 e armazenamento de favoritos com testes).

## D-012 — Orquestrador de carregamento de bibliotecas

- **Estado:** aceita e implementada no frontend (2026-11-06, acordo com o usuário).
- **Contexto:** o carregamento pós-login estava espalhado no `App.vue` (login, hidratação do cache, paginação, estado de carga) e acoplado ao `googleSyncService`; só havia um `MusicSource` de busca, sem uso real.
- **Decisão:** `src/services/library-sync/` concentra o ciclo de vida de qualquer serviço de música. Um provedor (`LibraryProvider`) implementa login, lista de playlists, páginas de faixas e, opcionalmente, cache; o `LibraryOrchestrator` cuida de estados, fila com prioridade e limite de simultâneos, deduplicação, cancelamento por época (logout descarta resultados atrasados), retentativas com espera crescente, motivo de parada da paginação e cache. O núcleo não conhece Vue nem YouTube; o app lê `getSnapshot()`/`subscribe` (`useLibrarySnapshot`). O YouTube Music entra por `createYouTubeProvider`.
- **Política de carga (revista em 2026-11-06):** a sincronização lista as playlists e depois prepara as faixas de todas em segundo plano, para ficarem prontas para tocar (`LibraryProvider.prefetchByDefault`; o YouTube Music liga por padrão e o usuário pode desligar no painel de sincronização). A passada é sequencial, em prioridade `background`: uma playlist por vez, com pausa entre playlists e entre páginas, pula as já completas do cache e para ao ser desligada, no logout, com sessão rejeitada ou após 3 falhas seguidas. O que o usuário pede (abrir, tocar, tentar de novo) passa na frente e reaproveita a carga em andamento. Decisão anterior (só a lista, faixas sob demanda) trocada a pedido do usuário; o custo é mais tráfego com o serviço a cada abertura enquanto houver playlist incompleta.
- **Interface:** indicador no cabeçalho (`SyncIndicator`) com painel por serviço e por playlist, progresso e erro nos cards, e "tentar de novo" na playlist com falha.
- **Consequência:** ids de playlist precisam ser únicos entre provedores (o `providerOf` procura por id). Um novo serviço é um novo provedor registrado em `library-sync/index.ts`; os dados da UI deixam de ser mutados no lugar e passam a ser snapshots imutáveis.
- **Revisão:** ao registrar o segundo provedor real, ou se a pré-carga em segundo plano for pedida.

## D-013 — Troca de faixa: contexto compartilhado e próxima faixa preparada

- **Estado:** aceita e implementada (2026-11-06, pedido do usuário); ganho ainda não medido em uso real.
- **Contexto:** cada faixa online refazia, em sequência, o trabalho de resolução: baixava a página inicial do YouTube Music **duas vezes** (uma para o script do player, outra para a configuração do InnerTube), lia do disco o script e a versão preparada (vários MB), chamava `/player`, resolvia `n`/`sig`, buscava o cabeçalho e **dois** pedaços com pausa de 350 ms entre pedidos, e só então iniciava o áudio.
- **Decisão:**
  - `youtube_page` guarda o corpo da página inicial na memória por 10 minutos, com um único download para chamadores simultâneos, e o descarta quando uma resolução que dependia dele falha. O resolvedor de mídia e o `/player` usam esse mesmo corpo.
  - O script preparado da revisão atual do player fica em memória (por caminho do script), sem reler o disco a cada faixa.
  - A partida busca o cabeçalho e **um** pedaço sem pausa entre eles (o `drive` continua enchendo o buffer e o reinício de seek já partia de um pedaço).
  - `prepare_youtube_audio_native_range` resolve a próxima faixa online da fila (URL, cabeçalho, índice e primeiro pedaço) enquanto a atual toca, 0,4 s depois de ela começar (as duas próximas faixas online, uma depois da outra); `play` consome essa preparação sem nenhum pedido. Dois espaços, validade de 8 minutos, só leitura (nada começa a tocar). Ajustado após o primeiro uso real: com 2,5 s de espera e um espaço só, pular a faixa duas vezes seguidas passava na frente da preparação (que leva ~1,8 s).
  - O log `YouTube playback start timings` registra, por faixa, se veio preparada, se a página e o script vieram do cache e os tempos de `/player`, solver, resolução, cabeçalho, primeiro pedaço, motor e total. Falhas de ativação passam a registrar um motivo seguro (`reason=`: código tipado ou código nativo; texto livre vira `unclassified`).
- **Consequência:** a primeira faixa depois de ficar parado ainda paga a resolução completa; as seguintes, e a troca manual ou automática para a próxima da fila, partem do que já estava pronto. Fica de fora a troca sem silêncio (o motor ainda encerra a faixa e abre a seguinte); isso exigiria uma segunda saída no motor.
- **Revisão:** comparar `total_ms` com `prepared=true` e `prepared=false` num uso real; se o silêncio restante incomodar, desenhar o motor com uma faixa seguinte pronta.

### D-013, primeiro roteiro real (2026-11-06)

Medido no app (playlist com 629 faixas, build com a preparação): faixa preparada começa em **73–86 ms** (era ~3 s antes da D-013); a automática no fim da faixa deixa ~290 ms de silêncio. Faixa não preparada leva 1,3–2,1 s: `/player` ~320 ms + **solver ~620 ms** + cabeçalho 60–900 ms (picos quando coincide com uma preparação) + ~160 ms de pedaço e motor. A primeira faixa da sessão levou 2041 ms (página inicial sem cache, ~770 ms a mais). Toques seguidos a cada 1,5 s não são acompanhados pela preparação (cada uma leva ~1,2 s). Voltar (1,6 s), repetir faixa (1,4 s) e aleatório (1,8 s) não eram preparados. O roteiro marcou 61 ms para a primeira faixa por medir depois da chamada que já espera a confirmação; corrigido.

Mudanças a partir disso: (1) o solver passa a rodar numa thread persistente (runtime e bundles carregados uma vez, prazo por trabalho, recriada se estourar o prazo), em vez de thread, leitura de dois arquivos e runtime novos a cada chamada; (2) `warm_youtube_playback_native_range` aquece página, script preparado e solver quando a conta conecta; (3) a preparação cobre a próxima, a anterior e a seguinte (3 espaços) e, com repetir faixa, a própria faixa; (4) o roteiro mede a partir de antes da chamada de tocar. Ganho dessas quatro ainda não medido.

Candidatos que ficaram de fora: seek leva ~880 ms (300 ms de espera para agrupar arrastes, 180 ms de debounce da interface e o pedido); adiar preparações enquanto uma troca do usuário resolve (para evitar picos de cabeçalho); preparar o primeiro do aleatório.

### D-013, segundo roteiro real e o custo do solver (2026-11-06)

Com a thread persistente e o aquecimento, o relatório melhorou (repetir faixa 1,4 s → 0,27 s; primeira faixa da sessão 2,0 s → 1,3 s com a página em cache), mas `solve_ms` **não baixou** (~500–600 ms): o custo não estava no setup do runtime. O bundle do solver executa `Function("_result", preprocessed_player)` a cada pedido, ou seja, compila e roda o player inteiro (3,7 MB) só para obter as funções `n` e `sig`; resolver o desafio em si leva milissegundos. Além disso, nos pulos rápidos o `solve_ms` subiu para 1,0 → 1,4 → 1,9 s: resoluções já abandonadas ocupavam a única thread e as novas esperavam na fila.

Decisão: `ejs_solver::solve_cached` avalia o player preparado uma vez por revisão (chave = caminho do script) e guarda as funções no runtime persistente (até 2 revisões); as chamadas seguintes não enviam o texto do player. `ejs_solver::prime` faz essa avaliação no aquecimento. Medido no player real em cache (teste `real_player_timing`, `--ignored --nocapture`): caminho antigo 510–565 ms por solve; novo 557 ms na primeira avaliação e **9–10 ms** nas seguintes. As respostas coincidem com as do caminho antigo (teste de paridade). Com solves de ~10 ms a fila da thread única deixa de importar; a espera só reaparece uma vez por revisão do player.

Estimativa para uma faixa não preparada: `/player` ~320 ms + solver ~10 ms + cabeçalho ~65 ms + pedaço e motor ~165 ms (≈ 0,6 s, antes ≈ 1,2 s). Ainda não medida no app.

### D-014, renovação da sessão do YouTube Music (2026-11-06)

Depois de um tempo o cookie guardado no login é recusado: a primeira página da biblioteca volta sem playlists e com `logged_in=0` (o app só gravava a sessão no login e nunca a renovava). Antes isso aparecia como "Sincronizado, 0 playlists". Agora `load_library_playlists` devolve `youtube_session_rejected` nesse caso (a interface o trata como erro de autenticação e preserva o cache; uma listagem vazia sem esse sinal é perguntada de novo uma vez e nunca apaga playlists conhecidas). `youtube_session_refresh::refresh_from_profile` renova sem login: abre uma WebView oculta no perfil compartilhado, carrega `music.youtube.com`, espera 3 s, recaptura os cookies e grava a sessão; uma tentativa por minuto, e sem perfil logado responde `NeedsLogin`. É a costura de credencial por plataforma: Android reimplementa com o cookie store da WebView; TV, sem navegador, responde `NeedsLogin` e usa outro fluxo (código de dispositivo, não verificado). Ainda não medido no app; renovação periódica com o app aberto fica para depois.

### D-015, ambiente e primeiro diagnóstico do Android (2026-11-06)

Ambiente fora do sistema, em `F:\SDK` (`jdk-17`, `android` com platform-tools, platform 34, build-tools 34.0.0 e NDK 27.2.12479018) mais os quatro alvos Rust Android; `scripts/android-env.ps1` define as variáveis só na sessão. `tauri android init` gerou `src-tauri/gen/android`. `windows-sys`, `webview2-com` e `windows-core` passaram para `[target.'cfg(windows)'.dependencies]` (quebravam o build Android). Diagnóstico por `cargo check --target aarch64-linux-android`: as dependências compilam; o que falta é `lib.rs`, inteiro sob `cfg(windows)` (comandos, logs, preferências, áudio, relay UMP, login por WebView2, DPAPI), e as duas listas `generate_handler!`. `audio`, `local_library`, `favorites` e `playlist_catalog` já não são Windows-only. Marco 1 definido pelo usuário: app abre, toca músicas locais e inclui YouTube Music (login por WebView do Android + cookies).

Fase A concluída: o backend compila para Android (`cargo check --target aarch64-linux-android` sem erros). Preferências, logs do app, comandos do player (áudio), biblioteca local, favoritos e catálogo saíram do `cfg(windows)`; `src-tauri/src/android_stubs.rs` responde `youtube_unsupported_platform` (ou vazio/falso onde a tela precisa degradar) para os comandos do YouTube, DPAPI e janelas que só existem no Windows, e há uma terceira `app_invoke_handler` para `not(windows)`. Windows continua com 210 testes passando. Modo dev: `vite.config.ts` lê `TAURI_DEV_HOST` (porta HMR 1421) para um aparelho físico alcançar o servidor; `tauri android dev` exige aparelho com depuração USB (não há emulador instalado). Layout em 375 px ainda é o de desktop (colunas cortadas, `min-width: 960px`): Fase D.

### D-016, conta do YouTube Music no Android (2026-11-06)

Caminho nativo do YouTube (sessão, HTTP, browse, `sabr`, `native_range`) sem `cfg(windows)`; Android compila com `--features native-range-playback` (o `rquickjs` gera as definições nativas via bindgen: libclang em `F:\SDK\libclang`, ver `scripts/android-env.ps1`). Login por plugin Kotlin (`YouTubeLoginPlugin` + `YouTubeLoginActivity`, registrado em `android_login.rs`): uma Activity com a WebView do Google no mesmo endereço do desktop, sem alterar user agent; o Rust consulta `status` (cookies que a WebView guarda para `music.youtube.com`/`www.youtube.com`, só `nome=valor`, sem atributos), monta a mesma `YouTubeSession`, grava e fecha a tela. Renovação sem login (`refresh`): WebView oculta carrega o site, espera 3 s e relê os cookies; entra quando a listagem volta `youtube_session_rejected`. A sessão em disco é cifrada com AES-GCM de uma chave do Android Keystore (prefixo `VDK1`; arquivo sem o prefixo é lido como está). `allowBackup=false`. Validado no moto g35: login e 6 playlists listadas nativamente. Pendentes: tocar faixa do YouTube no Android, sobreviver a reiniciar o app (Keystore), logout e renovação. Cookies da WebView do Android não trazem expiração: a sessão é tratada como sem validade conhecida e a rejeição do serviço dispara a renovação.

### D-017, reprodução nativa por faixa de bytes passa a ser padrão (2026-11-06)

`native-range-playback` deixou de ser experimental: validada no Windows e no Android, é o caminho principal. Agora é `default` no `Cargo.toml` e entra pelo CLI do Tauri em `build.features` do `tauri.conf.json` (o CLI roda o cargo com `--no-default-features`, então só o `default` não basta). Motivo: sem a feature o app cai calado no relay (caso de "You Know You Like It", `aac: invalid data`). Custo: todo build compila o solver (QuickJS e os parsers `oxc`). Se o app for compilado sem ela, o frontend registra um aviso (`youtube native playback is not built into this app`).


### D-018, licença: todos os direitos reservados (2026-11-06)

O projeto é proprietário. `LICENSE` na raiz, `"license": "UNLICENSED"` no `package.json` e `license-file` nos `Cargo.toml` (com `publish = false` no app). Componentes de terceiros (`ytmusicapi`, `yt-dlp/ejs`, `meriyah`, `astring`) mantêm as próprias licenças e avisos, descritos na seção Attribution do README.

### D-019, cache de faixas: worker isolado, cifrado, por playlist (2026-11-06)

Um `CacheWorker` singleton é o **único** que resolve, baixa e grava o cache; o player só lê. Comunicação por mensagens (`Enqueue`, `Cancel`, `Pause/Resume`, `Status`) e eventos de progresso, sem o player tocar nos arquivos.

- **Dono:** a flag de download é por **playlist** (desligada por padrão, sem interruptor geral). Uma faixa fica salva se qualquer playlist marcada a tem; o índice guarda quais playlists a seguram. Desligar a flag apaga na hora (com confirmação) o que só ela segurava.
- **Chave e integridade:** faixa + `itag`. O tamanho total vem do `clen` (ou do total do `Content-Range`); a entrada só é completa quando os bytes gravados batem. Escrita em `.part` cifrado e rename atômico; o `.part` retoma pelo último byte, e é descartado se o `clen` mudar.
- **Cifra:** AES-GCM em blocos (nonce derivado do índice do bloco, subchave por faixa), para o seek decifrar só o bloco necessário. A chave mestra usa `protect_data` (DPAPI no Windows, Keystore no Android).
- **Concorrência:** baixa em paralelo com o player só se a flag da playlist estiver ligada; pausa enquanto o player carrega ou faz seek; ritmo por chunks, sem rajada.
- **UI (depois):** menu de contexto da faixa (clique direito / toque longo) com "Propriedades" (estado, tamanho, formato e as playlists que a mantêm salva); gestor de armazenamento nas configurações.
- **Ordem:** índice + worker com testes; leitura cifrada pelo player; flag por playlist com estimativa de espaço; menu; gestor.

Nota (D-019, escolha e listas): as playlists com download ligado e a hora da última reconciliação ficam no índice do cache (o worker é o dono; sem `localStorage`). O worker não recebe ids da interface: lê a lista do catálogo de playlists (`playlist_catalog`), e só quando a listagem está completa (`terminal`), para nunca liberar faixas só porque ainda não foram vistas. `save_youtube_playlist_page` avisa o cache quando uma página é gravada; a primeira página de uma nova listagem manda `replace`, que troca a lista guardada (uma resposta vazia nunca apaga), para que remoções na nuvem cheguem ao cache. Quem lista playlists continua sendo o orquestrador (um dono só); no início ele relê, em segundo plano e em ordem de chegada, as ligadas com listagem velha. Fila FIFO do worker: faixa repetida entre playlists não baixa de novo (já salva, ou já na fila/ativa). Fase 2: favoritos.

### D-020, saúde da conexão: um monitor com três estados (2026-11-06)

`connectivity.rs` é o único lugar que sabe se a rede está de pé. Estados: `online`, `service-down` (uma máquina de referência responde, o serviço do YouTube não) e `offline` (nenhuma responde); distinguir os dois últimos evita pausar tudo como "sem internet" quando só o serviço está instável.

- **Como aprende:** (1) tráfego real: `youtube_http` reporta falhas de conexão/tempo esgotado e qualquer resposta HTTP (até status de erro prova o caminho); duas falhas em 30 s levantam a dúvida; (2) uma sonda, só em dúvida ou já fora do ar: `HEAD` (sem cookies, sem redirecionamento) a `connectivitycheck.gstatic.com/generate_204` (referência) e a `music.youtube.com` (serviço), qualquer resposta HTTP conta; fora do ar repete com espera 2, 4, 8, 16, 30 s; online não gera tráfego; (3) dicas da página (`online`/`offline`) só pedem uma sonda.
- **Ganchos:** `Hub::wait_online(timeout)` bloqueia até a rede voltar, `Hub::subscribe` avisa cada mudança, `report_failure`/`report_success` alimentam o monitor, `Hub::verify` decide na hora.
- **Cache worker:** ao falhar a conexão, pergunta ao monitor (`Link::verify`). Se a rede ou o serviço caiu, devolve a faixa ao início da fila, **não gasta tentativa** e espera o evento de volta; se o monitor não vê problema, é uma falha comum. O trabalho já gravado (blocos inteiros) é mantido.
- **Interface:** evento `connectivity`, comandos `get_connectivity` e `check_connectivity`, e um selo na barra superior só quando algo está errado ("Sem rede" / "YouTube indisponível").
- **Fica para depois:** a sessão de reprodução (falhar rápido offline, sem o atraso de 15 s e sem cair no relay) e o sinal do próprio Android (`NET_CAPABILITY_VALIDATED` via plugin Kotlin); por ora o celular usa só tráfego real e sonda.

Nota (D-019, espaço em disco): o app não pergunta se o usuário quer baixar muitas músicas; quanto guardar é escolha dele. A checagem existe só para garantir que há disco para cumprir a nossa parte: ao ligar a flag (com a listagem conhecida) estima-se o que falta (duração × 16 KB/s, +15 %; 3 min 30 s quando a duração é desconhecida) e exige-se que caiba **deixando 1 GB livre** para o sistema; se não couber a flag não liga e a interface diz de quanto precisa e quanto há livre. Se a listagem só fecha depois, a mesma checagem roda ali (uma playlist nunca reconciliada é desligada; uma já salva só deixa de receber faixas novas). Antes de cada faixa o worker confere o espaço com o tamanho real (`clen`); sem espaço, devolve a faixa ao início da fila, não gasta tentativa, avisa (`no-space`) e olha de novo a cada 30 s. Espaço desconhecido nunca bloqueia. O quanto está ocupado fica para o gestor de armazenamento (nas configurações).

Nota (D-020, reprodução ciente da rede): sem conexão (`offline` ou `service-down`) só tocam as faixas **baixadas**. Na interface, uma faixa do YouTube não salva fica bloqueada com o selo "Sem rede" (não é guardada na faixa, vai e volta com a rede); ao terminar uma música ou ao usar próxima/anterior, a fila **pula** as bloqueadas e, se não sobrar nenhuma tocável, avisa "não há outra música baixada na fila"; a preparação da próxima faixa não roda offline; clicar numa faixa bloqueada pede ao monitor que confira de novo (a rede pode ter voltado). No backend, `play_youtube_audio_native_range` recusa na hora (`youtube_offline`) uma faixa não salva quando o monitor diz que não há rede (conferindo antes com uma sonda), sem os 15 s de espera e sem cair no relay. Fica para depois: a faixa que já está tocando da rede quando a conexão cai (hoje a sessão falha após 3 tentativas; o ideal é esperar o monitor).

### D-021, controlador de fila no backend (2026-11-07)

**Problema:** no Android, com o app em segundo plano ou a tela apagada, a música parava ao fim de cada faixa e só voltava ao abrir o app. A fila morava na página: ela consultava a posição a cada 250 ms e escolhia a próxima faixa, e o Android congela a página (`WryActivity.onPause` chama `WebView.onPause`). Os botões da notificação passavam pela mesma página.

**Decisão:** quem avança a fila é o backend, que já guarda a ativação inteira (fila, índice, geração, repetição, `terminalBehavior`). `queue_controller.rs`:

- **Regras puras e testadas:** `auto_index` (fim da faixa: `stop`, `wrapToStart`, `restartCurrent`), `manual_index` (próxima/anterior só dão a volta com `wrapToStart`), `choose` (pula faixas `available == false` e, sem rede, as do YouTube não salvas; nunca dá mais de uma volta) com resultado `Play`, `End` ou `AllBlocked`.
- **Observador:** uma thread vê o fim da faixa pelo mesmo critério que a página usava (posição ≥ duração − 0,05 s) e chama `advance`, que monta a ativação seguinte (mesma fila e geração, `activation_sequence + 1`) e inicia a faixa pelo mesmo caminho dos comandos (`play_youtube_audio_native_range` / `play_local_audio`). Prepara depois a próxima faixa do YouTube.
- **Botões do Android:** play, pause, próxima e anterior são tratados em `android_media.rs` → `queue_controller::media_command`, sem passar pela página; só `seek` ainda vai a ela. O backend atualiza a notificação (`publish_current`).
- **Página:** continua dona da **edição** da fila (conteúdo, ordem, embaralhar); deixou de decidir o avanço de áudio nativo e segue o player pelo evento `player-state` (`applyNativePlayerSnapshot` já reconciliava faixa, índice e sequência). Avisos do controlador chegam como `queue-notice` (`all-blocked`, `advance-failed`).
- **Rede de segurança no Android:** `MainActivity` mantinha a WebView viva enquanto toca; retirada em 2026-11-17 (nota abaixo). O serviço segue segurando um `WAKE_LOCK` parcial enquanto toca.

**Fica para depois:** mover o resto (embaralhar, edição da fila) e a preparação de duas faixas à frente para o controlador; a faixa que já toca da rede quando a conexão cai.

Nota (D-019/D-020, faixa removida do catálogo): o YouTube Music mostra a faixa que saiu do catálogo esmaecida, com "!" no lugar da capa; no payload da playlist isso vem como `musicItemRendererDisplayPolicy` com `GREY_OUT` na linha. `playlist_tracks_from_payload` lê isso e grava `unavailableReason: "removed"` na faixa; `sanitize_track` só mantém esse valor (os outros motivos são calculados na hora e nunca grudam). Efeitos: o cache não a quer (`youtube_tracks_of`), a fila a pula (`playableTracks`) e a lista a mostra esmaecida, com "!" no lugar da capa, título riscado, selo "Indisponível" e sem coração. Uma faixa já marcada como "falhou" no cache sai do índice quando a playlist é listada de novo. O console registra `playlist page: rows=…, greyed_out=…` para conferir. Ainda a confirmar contra um payload real; o texto da página guarda a confiança em `GREY_OUT` como a chave mais provável, não verificada.

### D-022, downloads com o app fechado no Android (2026-11-07)

**Objetivo:** o worker do cache continua baixando com o app fechado, e uma notificação mostra o andamento.

- **Serviço em primeiro plano `dataSync`** (`DownloadService`). Só segura o processo e informa; o worker é o mesmo, em Rust, no mesmo processo. Sobe quando há trabalho, sai quando acaba: nada de `exit`; o Android recolhe o processo quando quiser, e o cache é seguro porque grava em blocos e retoma do último bloco inteiro.
- **Estado único** (`track_cache/status.rs`): `idle`, `downloading`, `waiting-network`, `waiting-space`, `waiting-wifi`, `paused-user`, `paused-system`, `done`, calculado de `Counts` (salvas, pendentes, com erro) e do `Gate` (o que segura o worker). O motivo que segura vence em ordem fixa: parada do sistema, pausa do usuário, preferência de Wi-Fi, rede, disco.
- **Pausas de fora** (`Hold::User`, `System`, `Metered`): cada uma liga e desliga sozinha; qualquer uma ligada segura o worker, sem gastar tentativa. `Event::Gate` avisa que o estado mudou sem dizer à interface para reler nada.
- **Notificação** (`android_download.rs` ↔ `DownloadControlPlugin`): barra de progresso, texto por estado e botão Pausar/Continuar. O progresso da faixa em curso é enviado no máximo uma vez por segundo; outras mudanças, na hora; uma só thread fala com a plataforma e só manda o estado mais recente.
- **Limite do Android 15:** `dataSync` roda no máximo 6 h somadas em 24 h. O sistema chama `onTimeout`; o serviço avisa o backend (`Hold::System`), troca a notificação por "Downloads pausados… toque para continuar" e para. Um temporizador próprio não serve, pois a contagem inclui o que o app já gastou antes. Retomar exige o app visível (o sistema não deixa iniciar o serviço de segundo plano): o botão e o toque na notificação abrem o app com `resumeDownloads`, e `MainActivity.onNewIntent` manda `resume`.
- **Só no Wi-Fi:** preferência guardada no índice do cache (`wifiOnly`), ligada em Configurações → Geral (só no Android). A plataforma informa se a rede é com limite de uso (`NetworkCallback`, `NET_CAPABILITY_NOT_METERED`); com a preferência ligada e a rede medida, o worker espera (`Hold::Metered`). Dados móveis e hotspot contam como medidos.

**A confirmar no aparelho:** o `onTimeout` chegar como descrito; o toque na notificação reabrir e continuar com o app fechado; o serviço sobreviver a fechar pelo "recentes". **Fica para depois:** o job de transferência iniciado pelo usuário (Android 14+), que não tem o teto de 6 h; "só carregando"; botão de cancelar.

Nota (D-022, o worker parava ao bloquear a tela — 2026-11-07): medido no celular com a tela apagada, o contador ficou parado por mais de 10 minutos com uma faixa em andamento (`.part` só com o cabeçalho, sem crescer) e a thread do worker dormindo no temporizador de 30 s; o cliente de rede tem timeout de 20 s, então não era uma requisição pendurada: o worker estava **segurado**, e a notificação seguia dizendo "Baixando" porque dois motivos de espera não eram reportados. Correções em `worker.rs`: (1) o "player ocupado" passou a **expirar sozinho no backend** (8 s; chamar de novo estende, avisar "livre" encerra na hora), em vez de depender do relógio da página, que não dispara com a página congelada ou recarregada; (2) o motivo é visível no estado (`Gate.player_busy`, fase `waiting-player`), e a queda de rede detectada pelo próprio worker (`unreachable`) também é publicada; (3) enquanto espera a rede, o worker **pergunta de novo ao monitor a cada 30 s** (`recheck_network`), para que uma mensagem "voltou" perdida não segure os downloads para sempre; (4) o laço dorme só até o fim do período de ocupado ou da próxima pergunta, e avisa qualquer mudança do que segura o worker. Não provado: qual desses motivos segurava o worker no aparelho; a validação é refazer a medição no celular. Abrir o app não destravou o contador, o que descarta a trava só do relógio congelado.

Nota (seek no celular — 2026-11-07): `seek_audio` e `stop_audio` roteavam para a sessão nativa (`native_range_session::seek` / `cancel`) só com `cfg(windows)`, embora a sessão exista onde o `native-range-playback` é compilado, inclusive no Android, que toca por ela. No celular o seek caía no seek genérico do motor, que não reinicia o stream no ponto pedido, e parar não cancelava a sessão. Agora o roteamento vale onde a funcionalidade é compilada. A validar no aparelho (arrastar a barra em faixa de rede e em faixa baixada).

Nota (D-021, passo 1 do backend dono da reprodução — 2026-11-07): "próxima" e "anterior" da tela, com o player nativo, deixaram de decidir a faixa na interface: `moveInQueue` manda `player_step(direction)` e o backend escolhe pela fila que guarda (as mesmas regras do avanço automático e dos botões da notificação: pula indisponível e, sem rede, não baixada; tenta a seguinte se uma falhar). A interface segue o resultado pelo evento `player-state`. O backend também avisa o worker de download de que o player está ocupado ao iniciar cada faixa (antes só a tela avisava), e esse "ocupado" expira sozinho. A tela mantém o caminho antigo só para áudio de navegador (sem player nativo). Pausar e retomar já eram comandos do backend; o seek agora passa pela sessão nativa também no Android. Próximos passos: repetir e embaralhar no backend; preparação à frente, notificação de mídia e posição por eventos.

Nota (D-021, espera em pausa e botão do headset — 2026-11-16): com a música pausada e o aparelho parado por um tempo, o play de um headset (o do capacete) não fazia nada. Três causas lidas no código, nenhuma medida no aparelho ainda: (1) `MediaPlaybackService` saía do primeiro plano ao pausar (`STOP_FOREGROUND_DETACH`), o processo virava "em cache" e o Android o congela ou encerra, então o botão não chegava a ninguém; (2) o `play` com nada carregado (fila terminada, faixa que falhou) ia para a página, que está congelada; (3) a saída de áudio aberta antes de o headset conectar é desconectada pelo Android na troca de rota e nunca era reaberta. Mudanças: o serviço **fica em primeiro plano também em pausa** (deslizar a notificação pausada encerra a espera, `ACTION_DISMISS`); `queue_controller::media_command` trata esse `play` reiniciando a faixa atual da fila (`restart_current`); o motor ganhou `OutputKeeper` em `decode_media`, que **para o dispositivo de saída em pausa** (antes ele tocava silêncio sem parar, mantendo o hardware de áudio acordado) e **reabre a saída quando o dispositivo reporta erro**, convertendo o que já estava decodificado para o novo formato. Para o processador: o espectro (FFT) só é calculado enquanto a interface o pede (`get_audio_levels` no último segundo), e não mais a cada bloco com a tela apagada. Limites: se o Android encerrar o processo mesmo assim, o botão não reabre o app (não há retomada a frio); retomar leva até 100 ms (intervalo em que o decodificador olha a saída). A validar no aparelho: play do capacete após longa pausa (com o headset conectando depois), pausa/retomada e seek no desktop e no celular, consumo com a tela apagada (`top -H`).

Nota (D-021, fim da rede de segurança da WebView — 2026-11-17): `MainActivity` deixou de manter a WebView rodando enquanto toca (`keepPageRunningWhilePlaying` saiu); a página congela em segundo plano, como o `WryActivity` faz por padrão. Medido antes no Moto G35 (APK debug, tocando): tela ligada, app 179–191% e renderizador 113–135% de um núcleo; tela apagada com a página mantida viva, app 28–34% e renderizador 7–20%, porque a página seguia consultando o visualizador a cada 33 ms e a posição a cada 250 ms, o que também mantinha o FFT ligado. O que ainda dependia da página em segundo plano era o `seek` da tela de bloqueio: agora `queue_controller::media_command` o trata (`seek_to`, pelo mesmo `seek_audio` da interface, com a requisição montada do estado do player). O tratamento de "fim de faixa" da página (`moveAfterTrackEnded` pelo evento `player-state`) já não é acionado pelo player nativo: o backend não envia `end`. Ao voltar para a tela, a página pede o estado ao player (`visibilitychange` → `rehydrateNativePlayer`). O `WAKE_LOCK` parcial continua, pois o backend precisa do processador para trocar de faixa. Fica com a página, e portanto parado em segundo plano: o preparo de playlists da sincronização e o áudio de navegador (sem player nativo).

Nota (D-022, ritmo do download — 2026-11-07): medido no celular, a criptografia e a gravação custam ~83 ms por faixa (AES-256-GCM em blocos de 64 KB, `fsync` de 5 ms por MB) contra ~15 s por faixa no total, e não há compactação no caminho: o tempo vinha do ritmo dos pedidos (17 pedidos de 192 KB por faixa, com pausa mínima de 350 ms entre cada). Mudanças: (1) o ritmo normal **não tem pausa entre pedidos** e leva **2 pedidos da mesma faixa ao mesmo tempo** (`PARALLEL` em `youtube_source.rs`; `run_ordered` devolve as respostas na ordem, e o gravador continua recebendo em ordem); nunca mais de uma faixa por vez (o worker é um singleton); (2) quando o servidor pede calma (HTTP 429 ou 503, código `native_range_throttled`), o worker devolve a faixa ao início da fila sem gastar tentativa, espera 60 s (dobrando até 10 min a cada novo pedido seguido), volta ao **ritmo cuidadoso** (um pedido por vez, pausa de 350 ms, como o player) e só retorna ao normal depois de 3 faixas sem novo pedido de calma; a notificação mostra "O YouTube pediu calma" (`waiting-server`). Não sei onde está o limite do servidor; a proteção existe por isso. A medir no aparelho: segundos por faixa e se aparece algum pedido de calma. Próximo degrau, só se não aparecer nenhum: 4 pedidos ao mesmo tempo.
