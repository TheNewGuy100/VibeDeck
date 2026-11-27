# UI, acessibilidade e visualizadores

Revisado em 2026-10-21 por migração documental. [Índice](README.md).
Contratos abaixo são requisitos; cobertura parcial não significa validação integral.

## Biblioteca e importação

- Importação local: alvo por teclado com estados vazio/loading/erro/importação; progresso/cancelamento/resumo em `role="status"`/`aria-live`. Playlist online não oferece drop local.
- `Escolher pasta`: diálogo nativo em Tauri, `webkitdirectory` só fora dele; cancelamento silencioso, caminho ausente pelo toast existente.

## Regras visuais e acessibilidade

- Marca lateral: `public/vibedeck-logo.png` transparente, `object-fit: contain`. Ícone Windows mantém badge circular de alto contraste.
- Faixa atual preserva índice estável, badge, favorito, duração e grid; marcador dentro da borda. Estados normal/current paused/current playing/hover/focus/reduced-motion; `aria-current="true"` e anúncio de play/pause.
- Não aninhar elementos interativos: ação da faixa, favorito e capa têm comportamento de teclado separado. Clique/teclado da capa real não inicia playback; fallback decorativo não abre viewer.
- Modais/settings: semântica de diálogo, Escape e focus-visible; foco gerenciado e restaurado. Acessibilidade completa de settings ainda é lacuna.
- Overlays ficam na região de conteúdo dona e visíveis até resposta terminal. Tooltips não capturam ponteiro, escapam stacking contexts e são limitados ao viewport.
- Background visualizer é fixo e não participa do layout da playlist.
- `TrackArtworkViewer`: props `track`/`origin`, evento `close`, Teleport para body, trava scroll, trap de Tab, restaura foco na capa; fecha por Escape/backdrop/botão. Anima do retângulo de origem para card glass de até 450 px, arte quadrada viewport-safe (imagem atualmente até 380 px), backdrop blur/dim, tema claro próprio.
- Tilt/gloss: coordenadas normalizadas/clamp, suavização por um RAF; reduced-motion desliga tilt/transform de abertura/lift. Testes em `src/components/track-artwork-viewer.test.ts`.
- Controles numéricos sempre limitados. Serpents: grupos Cobras/Iluminação só em `kind="serpents"`, fieldsets/select/range/button nativos; painel geral possui scroll, canvas não tem overlay interativo. Preferências Rust revisionadas são fonte compartilhada.

## Componentes e cobertura

| Componente | Responsabilidade / cobertura |
|---|---|
| `VisualizerCanvas` | Canvas, histórico e inspeção; runtime Canvas ainda necessário |
| `VisualizerControls` | Grupos/limites/overflow; `visualizer-controls.test.ts` |
| `FrequencyRangeControl` | Min/max e handles cruzados; teste dedicado pendente |
| `VisualizerPicker` | Seleção/preview/responsividade; interação pendente |
| `PlaylistLoadingOverlay` | Bloqueio até terminal; `playlist-loader.test.ts` |
| `PlaylistShuffleButton` | Shuffle vazio/único/habilitado; interação pendente |
| `TrackArtworkViewer` | Modal/tilt/octantes/foco/reduced-motion; testes dedicados |
| `PlayerSandboxFrame` | Teste manual isolado; testes dedicados e de diagnóstico/bridge |

## Sandbox de diagnóstico

- Debug de sessão separado: `public/session-debug.html`, iniciado por `npm run session:debug`, sem montar a UI principal. Botões nativos, foco visível, status anunciado, confirmação antes de substituir snapshot e controles desabilitados durante cada operação. Não é o sandbox de playback abaixo; roteiro e limites em [validação](validation.md). Validação visual/teclado em Tauri ainda pendente.

- Apenas em settings Developer com modo developer ativo. `srcdoc`, `sandbox="allow-scripts"`, sem allow-same-origin/autoplay; CSP nega rede/mídia. Sem Tauri, cookies ou sessão dentro do iframe.
- Mensagem de request contém só versão e ID válido de 11 caracteres. Host valida schema, `event.source`/WindowProxy exato, conexão e busy; usa fluxo normal de ativação. Substitui fila e pode emitir som: nunca disparar automaticamente, não persistir ID.
- Host só retransmite diagnóstico allowlistado da mesma ativação; snapshot antigo não é atual. `safeSummary` redige texto inseguro; fallback de erro usa código/etapa fixos, nunca erro cru.
- Cobertura: `player-sandbox-frame.test.ts`, `player-diagnostic.test.ts`, `google-sync.test.ts`.

## Contrato dos visualizadores

- Analyzer: callback CPAL, rustfft de 2048 amostras/hop 1024, 32 bandas normalizadas (~21,3 ms a 48 kHz / 23,2 ms a 44,1 kHz).
- Aquisição separada do render: polling Tauri 33 ms, no máximo um `get_audio_levels` pendente; render em RAF, alvo 60 FPS/16,67 ms.
- Spectrograma: captura configurável (default 20 ms), histórico limitado a 10 s; não copiar histórico por frame nem reescrever timestamps ao mudar cadência.
- `active` reage ao áudio; paused/idle têm ambient sutil sem inventar níveis/histórico. Limpar níveis/colunas anteriores ao pausar/sem faixa. Reduced-motion desliga ambient e renderiza uma vez.
- Instâncias invisíveis renderizam uma vez e param RAF. Cache de contexto/gradientes quantizados, buffers de pontos reutilizados. DPR Canvas até 1,5; Serpents3D default/cap 1,25; `getStats()` expõe último/médio/máximo e orçamento.
- Barras: verde até 50% da altura, transição suave ao vermelho entre 51–100%, vermelho só no topo, nunca overlay sólido.
- Tooltip hoje estima bandas log 20 Hz–24 kHz; preferir limites/sample rate reais do analyzer. Canvas inspecionável requer wrapper acessível/equivalente de teclado.
- Riscos não resolvidos: FFT/alocações no callback, latência do polling, smoothing inconsistente, globals por faixa, draw por célula; FPS sustentado em GPU real não medido. A antiga afirmação “decoder sempre espera download completo” não descreve o GrowingReader incremental atual.
- Procedimento de teste: [validação](validation.md).
- Logs (modo desenvolvedor): drawer em tela cheia (100vw x 100dvh) que sobe de baixo, aberto pelo botao `Logs` do cabecalho; Esc fecha e devolve o foco. Fluxo cronologico (mais antigo em cima) que segue o fim enquanto o leitor esta no fim; rolar para cima pausa e mostra `N novos`. Filtros: busca, nivel e fontes (chips com contagem). Linha expande para detalhes/copiar. Sem botao Limpar (o buffer de 2000 eventos gira sozinho); Copiar e Exportar no lugar. Aba `Janelas` lista WebViews.
- Niveis de log: debug, info, warn, error. O filtro e por severidade minima (Tudo, Info+, Avisos+, Erros). O backend infere o nivel pela mensagem (warn: retry/fallback/stale/skipped/blocked/incomplete/renew; debug: snapshot/hydrated) e um nivel explicito em `writeAppLog`/`logUi(msg, level)` vence a inferencia.
- Favoritos: persistidos no nativo (`favorites.json`), uma entrada por fonte + id. A UI deriva tres listas da mesma fonte: `favorites` (Global), `favorites-local` e `favorites-youtube`; nao aceitam importacao nem configuracao. Favoritar atualiza a tela na hora e confirma com o nativo (o ultimo toque vence; falha reverte e avisa). Faixa local favoritada cuja copia foi apagada continua listada como indisponivel.
- Fontes (tela): hub de bibliotecas locais (cards com faixas e tamanho; criar, renomear, excluir, importar aqui), banner de arquivos sem uso com revisao antes de apagar, cards dos tres favoritos e estado da conta do YouTube. Dialogos com semantica de dialogo, foco no campo, Esc fecha e devolve o foco, validacao de nome igual a do nativo. A barra lateral agrupa FAVORITOS, BIBLIOTECAS LOCAIS e YOUTUBE MUSIC; `Todas as locais` e a visao agregada. Pasta escolhida no seletor vira biblioteca com o nome dela (subpastas opcionais); soltar arquivos sobre uma biblioteca importa para ela.
- Indisponibilidade: `unavailableReason` (`signed-out`, `file-missing`) em `LibraryItem`, com `isTrackUnavailable`/`playableTracks` em `services/track-availability.ts`. Faixa indisponivel continua listada (esmaecida, selo e dica), fica fora de toda fila (proxima, anterior, repeticao, aleatorio) e nao inicia por clique. Favoritos do YouTube ficam listados com `signed-out` enquanto a conta nao esta conectada e voltam ao reconectar.
- Sair da conta: o nativo apaga sessao e catalogo de playlists (inclui `.bak`, `.tmp`, `.corrupt-*`); o app limpa busca, cache de carga e, se tocava do YouTube, para o audio. Ao abrir, o catalogo em cache so e mostrado com sessao valida.
- Login do YouTube Music: a espera (`services/youtube-login.ts`) aguarda 1,5 s antes da primeira checagem e tolera ate 8 erros seguidos de "janela ainda nao pronta" (`youtube_cookie_capture_*`); janela fechada ou outro erro encerra na hora com mensagem propria, e o app nao abre uma segunda janela depois de um login cancelado. Logs em `youtube-auth`: inicio, janela aberta, retentativas (aviso), progresso a cada 30 s, conectado ou falha com codigo e tempo. Codigos nativos nunca levam URL, cookie ou conta.
- Login: cookies de dominio (`.youtube.com`) e de host (`youtube.com`) com o mesmo nome e caminho sao cookies distintos e ambos sao mantidos; so identidade igual (incluindo host_only) com valor diferente continua falhando (`youtube_session_ambiguous_cookie`), com um registro dos atributos em conflito (nome, dominio, caminho, flags; nunca valores). A espera nao encerra por erros de conteudo de cookie (ambiguo/invalido): segue ate o limite de tempo e entao reporta o codigo.
- Login: copias do mesmo cookie (mesma identidade e mesmo valor) que so diferem em validade ou flags, sobras de sessoes anteriores, sao mescladas: vale a Secure e, entre elas, a de maior validade. So valores diferentes sob a mesma identidade falham como ambiguos (o log mostra atributos em conflito, nunca valores).
- Login: cookies de autenticacao (SAPISID, SID, __Secure-*PSID*, LOGIN_INFO etc.) com copias de valores diferentes continuam reprovando a captura. Qualquer outro cookie (ex.: `__Secure-YNID`, `VISITOR_INFO1_LIVE`) com copias divergentes e descartado inteiro, nao enviado, e o log lista so os nomes descartados.
- Fontes (organizacao): a tela abre com um card por fonte (Biblioteca local, YouTube Music, Favoritos) em formato de abas (setas, Home e End navegam; a escolha fica salva) e lista abaixo o conteudo da fonte escolhida. O bloco FONTES saiu da barra lateral; YouTube Music mostra estado da conta, conectar/desconectar e as playlists sincronizadas.
- Cards de fonte: visual neutro (sem cor por fonte; a selecionada ganha o destaque verde do app), area de imagem 16:9 em cada card com selo de status (Neste computador, Conectado, Desconectado, Todas as fontes) e abaixo nome, contagem e descricao. As imagens sao `public/sources/local.svg`, `youtube.svg` e `favorites.svg`: trocar o arquivo (mesmo nome) troca a arte; se a imagem falhar, o card mostra so o fundo em degrade.
- Cards de playlist (`PlaylistCard`): mosaico de ate 4 capas (ou inicial), nome em ate 2 linhas, meta e aviso; ao passar o mouse ou focar aparecem Aleatorio e Tocar (sempre visiveis em telas de toque); selo `Tocando` na playlist da fila; botao de Tocar vira spinner enquanto a playlist e preparada. Tocar pelo card nao sai da tela Fontes: a playlist vira a selecionada, uma playlist online e carregada inteira antes (a fila precisa de todas as paginas), faixas indisponiveis sao puladas e, sem faixa tocavel, aparece um aviso.
- Sincronizacao: indicador no cabecalho (`SyncIndicator`) mostra o estado das contas (Sem conta conectada, Conectando, Sincronizando N, Playlist incompleta, Erro, Sincronizado). O painel lista cada servico com Conectar/Atualizar lista e as playlists carregando (com barra de progresso quando o total e conhecido), na fila, incompletas ou com erro e "Tentar de novo". Os cards de playlist do YouTube mostram o mesmo progresso e o erro, e a tela da playlist mostra o erro com "Tentar novamente".
- Preparo em segundo plano: o painel de sincronizacao mostra "N de M playlists prontas para tocar", o progresso da passada ("Preparando playlists 2 de 5", ou "Preparo interrompido" com o motivo) e o interruptor "Preparar playlists em segundo plano" (salvo no navegador). A tela do YouTube Music mostra quantas playlists estao prontas.
- Playlists de episodios (`VLSE`, "Episodios para mais tarde"): o parser le tambem `musicMultiRowListItemRenderer` (melhor esforco, sem esquema publicado) e uma resposta sem nenhuma linha vira playlist vazia (sem erro, com o card "Playlist vazia"). Se houver linhas que nao foram lidas, o log registra so as contagens por tipo de linha (`songs`, `episodes`), nunca ids ou textos.
- Aba `Roteiros` do drawer de logs (antes `Player`): cada roteiro é uma seção colapsável, fechada por padrão; executar abre a seção. Roteiros: `Roteiro do player` (qualquer playlist) e `Roteiro local` (só playlist 100% local; limites mais apertados: início > 0,8 s e silêncio entre faixas > 0,7 s dão atenção; passo final `Trocar para outra biblioteca`, que toca a primeira faixa de outra biblioteca local e confere que a fila foi substituída; sem outra biblioteca o passo é pulado). Um roteiro por vez. Detalhe do roteiro do player:
Roteiro de testes do player (modo desenvolvedor, drawer de logs, aba `Player`): toca de verdade a playlist aberta (4+ faixas tocaveis) e mede primeira faixa, proxima com tempo e em toques seguidos, anterior, pausa/retomada, seek, troca automatica no fim, repetir faixa e aleatorio. Passo a passo com OK/Atencao/Falhou, tempos e nota; "Copiar relatorio"; cada passo tambem vai para o log como `player test: step=...`. So le e toca; ao fim deixa o player pausado e a repeticao desligada.

## Celular (Android), até 760 px

Feito em `src/mobile.css` (carregado por último) e pequenos ajustes no `App.vue`; acima de 760 px nada muda. Menu lateral vira gaveta modal (`role="dialog"`, `aria-modal`, `inert` quando fechada, fecha ao escolher qualquer item, abre sempre no topo, Configurações e Logs fixos no rodapé da gaveta). Barra superior só com ícones de 44 px (menu, busca, sincronização, conta); o painel de sincronização ocupa a largura da tela. Player em duas linhas (faixa e favorito em cima; anterior, play, próxima e progresso embaixo; volume oculto; repetir e fila ao lado dos controles), com `aria-valuetext` no progresso. Lista de faixas sem origem e duração; o título da playlist não se repete sob o hero; cards de Fontes com arte mais baixa; textos "este dispositivo" em vez de "este computador". Visualizador entre a barra e o player, com botão de fechar. Configurações em diálogo com seções roláveis. Margens do sistema (barra de status, recorte e teclado) vêm do `MainActivity.kt`, não do CSS. Toques de 44 px, anel de foco visível, contraste maior nos textos secundários e transição da gaveta desligada com `prefers-reduced-motion`. Pendente: botão voltar do Android para fechar gaveta e diálogos, tema claro, tela de logs e fluxos de importação local (seletor de arquivos do Android) em 375 px.


## Downloads por playlist (D-019)

- **Botão de download** ao lado da engrenagem da playlist (`PlaylistDownloadButton`): ícone de seta para baixo, contornado quando inativo e preenchido na cor de destaque quando ativo (`aria-pressed`). O rótulo informa o progresso ("Baixando: 3 de 12"). Não aparece em playlists só locais nem nos favoritos locais.
- **Ligar** manda a lista de ids do YouTube da playlist ao worker; **desligar** pede confirmação quando há faixas salvas e apaga o que só essa playlist segurava. A escolha pertence ao worker (guardada no índice do cache), não à interface: a interface só liga/desliga e espelha o estado. O worker lê a lista de faixas do catálogo de playlists; ao iniciar, as playlists ligadas com listagem velha (mais de 6 h) são relidas em segundo plano, uma a uma, pelo orquestrador (não em rede celular nem com economia de dados).
- **Selo na faixa**: ao lado do título, `CircleCheck` para "Baixada neste dispositivo" e `LoaderCircle` pulsando para "Baixando" (sem animação com `prefers-reduced-motion`). Faixas locais nunca recebem selo.
- **Estado** vem do worker (`get_track_cache_snapshot` e o evento `track-cache`); `play` e o seek chamam `signalPlayerBusy`, que pausa os downloads por alguns segundos.
- Pendente: menu de contexto com "Propriedades" e o gestor de armazenamento.

## Estado da rede (D-020)

- **Selo na barra superior** (`ConnectivityBadge`, ao lado do indicador de sincronização): aparece só quando algo está errado. "Sem rede" (ícone de Wi-Fi cortado) ou "YouTube indisponível" (nuvem cortada). É uma região `role="status"` sempre presente, para a mudança ser anunciada. No celular fica só o ícone (44 px), com o texto no `title` e para leitores de tela.
- Os eventos `online`/`offline` do navegador só pedem uma sonda ao app (`check_connectivity`); o veredito é do monitor nativo.

## Sem conexão: só o que está baixado toca (D-020)

- Offline (ou com o YouTube indisponível), as faixas do YouTube **não baixadas** ficam bloqueadas na lista: esmaecidas, `aria-disabled`, selo "Sem rede" e a explicação no `title`. As baixadas e as locais continuam normais.
- Próxima/anterior e o fim da faixa **pulam** as bloqueadas; se nenhuma sobrar, aparece "Sem conexão: não há outra música baixada na fila." Clicar numa bloqueada mostra o motivo e pede ao monitor que reconfira a rede.
- Ao ligar o download de uma playlist sem espaço suficiente em disco (deixando 1 GB livre), o botão não liga e um aviso diz de quanto precisa e quanto há livre.

## Visualizador em tela cheia e preferências de reprodução (2026-11-27)

- O visualizador da gaveta ocupa a linha do meio, dentro do padding, e é recortado nela. Antes cobria a gaveta inteira, então as barras subiam sobre o cabeçalho e iam até a borda da janela. A área vai até 20 px da borda da janela.
- A frase "Reagindo ao áudio em reprodução" saiu. Quando pausado, continua "Dê play para ativar o movimento".
- Volume, mudo, modo de repetição e a última playlist aberta são guardados nas configurações do usuário (`vibedeck:user-settings`). O volume salvo vai ao backend antes de a tela ler o estado dele: o backend começa em 100% e isso sobrescrevia a preferência. Ao abrir o app, a última playlist aberta volta se estiver na tela inicial.
- Não validado na tela ainda: a altura e a largura das barras em janela pequena e em modo claro, e a volta à playlist depois de reiniciar.

- Capas em alta (2026-11-27): a visualização grande tenta primeiro a maior capa do YouTube (`maxresdefault`, depois `sddefault` e `hqdefault`) e, nas capas do Google, pede `=w800-h800`. Uma imagem com menos de 200 px de largura é tratada como o placeholder cinza do YouTube e troca pela próxima. Regras em `src/services/cover-art.ts`.
- A capa do player fica dentro do quadrado da miniatura (`.mini-cover`), e não mais numa imagem solta por cima da barra. Com capa, o fundo do quadrado é o verde padrão do app (`#b9f36b`).
- Capa grande (2026-11-27): a inclinação e o brilho seguem o ponteiro em toda a janela da visualização, não só sobre o card, e o brilho do vidro ficou mais forte. Medido contra a janela inteira; o teste de direção foi ajustado para isso.
- Capa grande, transição (2026-11-27): a capa que a faixa já tem aparece de imediato; a maior versão é pré-carregada em segundo plano e trocada só quando é uma imagem real (não o placeholder). Os endereços já carregados ficam em memória durante a sessão.
- Visualizador de fundo da playlist (2026-11-27): ocupa toda a área ao lado da sidebar, entre a barra superior (72 px) e o player (92 px). Antes era limitado à coluna central de 1080 px.
- Barras do visualizador (2026-11-27): margem lateral mínima de 16 px (2,5% da largura) em cada lado, para que a primeira e a última barra não encostem nas bordas da área.
- Fila (2026-11-27): ao abrir, a fila rola até a faixa que está tocando e segue a troca de faixa enquanto está aberta. A marcação usa o estado do backend (snapshot) quando a reprodução é nativa, porque a faixa da tela pode ficar atrás durante a transição.

- Visualizador e volume (2026-11-27): os níveis do espectro descrevem a música, não a saída, então 20% e 100% de volume desenham as mesmas barras para a mesma faixa. O backend analisa o áudio antes do volume, e a tela não aplica mais ganho de compensação pelo volume.
- Reatividade do mascote (2026-11-27): leitura do visualizador a 16 ms (era 33 ms); batida medida contra a média recente do baixo (~150 ms), e não contra a amostra anterior, então o baixo sustentado não vira batida; liberação da batida em 150 ms; escala do mascote 0,22 (era 0,14), raio das órbitas +70% (era +45%), e a energia acelera as órbitas. Testes de resposta do mascote continuam passando.

## Adaptações para Android TV e Android (proposta, 2026-11-27)

Estado: **proposta para revisão**, nada disto está implementado. Alvos: desktop Windows, Android (celular) e Android TV (Google TV), com a mesma base de código.

### Princípios

- **Foco é o cursor da TV.** Todo elemento interativo recebe foco por direcional, mostra um contorno visível e segue a ordem visual da tela (esquerda para direita, cima para baixo).
- **Nada depende de hover ou arrasto sem alternativa.** O que hoje só funciona com mouse ganha um equivalente por teclado/controle.
- **Distância de leitura.** Na TV o texto e os alvos são maiores e o contraste sobe; o conteúdo não encosta nas bordas.
- **Três modos, não um caso do celular.** Desktop, celular (até 760 px, `mobile.css`) e TV (layout próprio, ativado por Leanback ou por tamanho de tela de 10 pés).

### Tela a tela

| Tela / área | Hoje (desktop) | Na TV e no Android | Ponto a decidir |
|---|---|---|---|
| Sidebar (navegação, favoritos, bibliotecas, YouTube Music) | Lateral fixa, com scroll | Na TV: faixa à esquerda que recebe foco, abre em foco, fecha com voltar. No celular: gaveta (já existe) | Quanto da sidebar aparece sem foco |
| Barra superior (busca, configurações, conta) | Fixa no topo | Na TV: a busca abre um teclado na tela; configurações e conta viram itens focáveis | Teclado de TV ou ditado por voz |
| Lista de faixas | Linhas com hover e coração | Foco em linha, OK toca, menu (botão de opções) abre favorito/fila. Sem hover | Quantas linhas por tela (espaço vertical) |
| Player (barra inferior) | Controles com mouse e arrasto na barra | Play/pausa, anterior e próxima com foco; a barra de progresso anda com esquerda/direita em passos de 10 s | Passo do avanço |
| Fila (painel) | Painel lateral | Painel que ocupa a altura da tela, foco na faixa atual ao abrir (já é assim) | Largura em TV |
| Capa em tela cheia | Inclinação e brilho seguem o ponteiro | Sem inclinação: capa centralizada, OK/voltar fecham. O brilho pode ficar parado | Animação de abertura |
| Visualizador em tela cheia | Cobre a gaveta, com controles de desenvolvedor | Sem controles de ajuste; só os visualizadores, com controles em uma aba de configurações | Quais visualizadores valem em TV |
| Configurações | Abas laterais | Abas no topo, foco entre seções, itens em lista | Quantas seções por tela |
| Biblioteca local e YouTube | Cartões e listas com scroll | Grades com foco; cartões maiores | Número de colunas |

### Medidas técnicas

- **Margem de segurança (overscan):** conteúdo fora de uma área de cerca de 5% nas bordas (3% no topo e no fundo, quando a TV corta).
- **Tamanho mínimo de alvo:** 48 px de altura para qualquer item focável na TV (o celular já usa 44 px).
- **Foco:** contorno de 3 px com contraste de pelo menos 3:1 contra o fundo, em todos os temas.
- **Visualizadores:** medir o desempenho num chip de TV antes de liberar o mascote e o espectro em tela cheia (mesma medição do Moto G35: CPU por thread e RAM do processo e do renderizador).

### Ordem de trabalho sugerida

1. Foco e ordem de navegação nas telas principais, testados no emulador de celular com `adb shell input keyevent`.
2. Layout de TV (margem, tamanhos, sidebar com foco) num emulador de Android TV.
3. Desempenho dos visualizadores no chip da TV física.
4. Ajustes finos de design com a TV em mãos.

### Perguntas em aberto

- Busca na TV: teclado na tela, ditado por voz, ou só navegar pela biblioteca?
- O visualizador de espectro e o mascote devem existir em TV, ou só em celular e desktop?
- O controle remoto deve ter atalhos próprios (por exemplo, botão de canal para próxima faixa)?
- Cabeçalho no menu lateral, só TV (2026-11-27): no layout de TV (`html.tv-layout`, detectado pelo user agent do Android TV ou pela chave de teste `vibedeck:layout-mode` = `tv`), a barra com busca, configurações, sincronização, conexão e conta vai para o topo do menu lateral (teleport para `.sidebar-header-slot`). Desktop e celular mantêm o cabeçalho acima da página.
