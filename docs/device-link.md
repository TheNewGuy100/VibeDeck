# Controle entre aparelhos

Estado: **planejado (rascunho para discussão), nada implementado.** Registrado em 2026-12-01. Na busca no código Rust, no Kotlin e na documentação, não foi encontrada comunicação direta entre aparelhos. A fila controlada pelo Rust é a candidata a reaproveitamento.

## Papéis

- **Player:** o aparelho que está tocando (PC ou TV). Recebe as conexões e tem a palavra final.
- **Controle:** envia pedidos e só muda a tela quando o Player confirma.

## Conexão

1. **Descobrir:** o Player se anuncia na rede local; digitar o endereço é a alternativa. O anúncio leva o mínimo: sem conta e sem o que está tocando.
2. **Parear, uma vez:** o Player mostra um código, digitado no Controle. Expira em cerca de 2 minutos e aceita poucas tentativas.
3. **Conectar:** canal criptografado, com os dois lados conferindo as chaves guardadas.
4. **Apresentar:** versão do protocolo e recursos suportados. As permissões vêm do cadastro no Player, nunca do que o Controle declara.
5. **Sincronizar:** estado completo e depois as mudanças.

Antes do pareamento nenhum comando é aceito e nada sobre a reprodução é revelado.

## Descoberta e transporte (camadas trocáveis)

Registrado em 2026-12-02, **planejado**. A descoberta e o transporte ficam atrás das mesmas regras de mensagem, e cada aparelho usa o que suporta:

| Aparelho | Descoberta | Transporte |
|---|---|---|
| Celular | BLE, mDNS ou QR | rede local, Nearby ou hotspot do host |
| PC e TV | mDNS ou código digitado | rede local |

- **Rede local (mDNS e conexão direta):** caminho principal, a única camada que vale para PC e TV.
- **BLE (só celular):** achar a sala e enviar um pedido de entrada. Não é transporte de comandos.
- **Nearby Connections (só Android, Play Services) e hotspot do host:** reserva quando a rede isola os aparelhos ou não existe. Não prometer "sempre funciona".
- **Sala aberta por tempo limitado:** o host só anuncia (BLE e mDNS) com "convidar pessoas" ligado e fecha depois de alguns minutos. O anúncio nunca leva conta, nome de usuário nem o que está tocando.
- **O QR é a âncora de confiança:** descoberta só sugere uma sala. O QR (ou o código mostrado no host) confirma que é o host certo, e leva **os endereços candidatos e a porta**, então o mDNS é conveniência, não requisito.

### Pedido de entrada por BLE

- Leva só um identificador aleatório e uma chave temporária; nunca comando de música, nunca autoriza nada.
- O host mostra na tela quem pediu e aprova com um código, como no pareamento. A resposta ao pedido precisa de um caminho de volta (o host também anuncia, ou uma conexão BLE curta); o mais simples é o host mostrar na tela e o convidado seguir pela rede local com o código.
- Pedidos repetidos são ignorados e há limite de frequência; sala fechada não responde.
- No Android a escuta em segundo plano tem limites do sistema: só com o app aberto ou no modo "procurar sala".

### Riscos do mDNS (a verificar)

- Rede de visitantes e alguns roteadores **isolam os aparelhos** ou filtram multicast.
- Android: economia de bateria e Wi-Fi em repouso podem descartar multicast; VPN no celular pode bloquear a rede local.
- Windows: aviso do firewall na primeira vez; pode haver mais de uma interface (VPN, hotspot) e o endereço anunciado ser o errado.
- Registro velho depois que o host cai sem avisar (sem mensagem de saída).
- Hotspot do host: o endereço do host é o da porta de entrada da rede, e o QR o leva.

### Biblioteca de mDNS (levantamento em 2026-12-02, no crates.io e no README; nada compilado)

- **Candidata: `mdns-sd`** 0.22 (MIT ou Apache-2.0, atualizada em 2026-11-17, ~4 milhões de downloads recentes). Anuncia e procura, sem runtime assíncrono (uma thread própria e canais), suporta Windows, Linux e macOS, IPv4 e IPv6, e envia mensagem de saída ao encerrar. Poucas dependências (`if-addrs`, `mio`, `socket2`, `flume`, `fastrand`, `socket-pktinfo`).
- **Descartadas:** `libmdns` (só anuncia, última versão em 2025-09), `zeroconf` (depende de Bonjour ou Avahi no sistema; licença fora do padrão), `simple-mdns` (pouco uso), `mdns` (parada desde 2021), `searchlight` (parada desde 2023).
- **A verificar:** a biblioteca não lista Android como suportado. No Android, o plano é a API do sistema (`NsdManager`, em Kotlin), que conversa com a `mdns-sd` do PC pelo padrão DNS-SD, mas isso precisa de teste; também controle de qual interface anuncia (VPN, virtual) no Windows, e o aviso do firewall.
- Adicionar a dependência pode puxar versões novas: conferir o `Cargo.lock` antes (aconteceu com o plugin de instância única, ver [release](release.md)).

### Laboratório de descoberta (`tools/device-link-lab`)

Projeto separado do app (como as outras ferramentas de `tools/`), só com `mdns-sd` e `if-addrs`. Anuncia `_vibedeck-lab._tcp` com versão e um id aleatório (nada de conta nem do que toca) e responde uma linha por TCP. Comandos, na pasta da ferramenta:

```powershell
cargo run -- interfaces
cargo run -- host --seconds 60
cargo run -- find --seconds 15
```

**Medido em 2026-12-02, só neste PC (host e busca na mesma máquina; nenhum celular ainda):**

- Achou o serviço em **~80 ms** e a conexão TCP respondeu em menos de 1 ms.
- **Um anúncio gera várias respostas:** os endereços chegam aos poucos (4 eventos de "encontrado" para um só serviço). O app precisa juntar por nome e atualizar a lista, não tratar cada evento como uma sala nova.
- **Endereços demais:** além do da rede (192.168.x), apareceram o de uma interface virtual (WSL/Hyper-V, 172.23.x) e três IPv6 de link local, alguns repetidos. O convidado deve tentar primeiro os endereços da **mesma sub-rede** que o dele, deixar os de link local para o fim (precisam do escopo da interface) e limitar o tempo de cada tentativa.
- **O "adeus" funciona:** ao encerrar o host, o `find` viu o serviço sumir na hora.
- O firewall do Windows pode perguntar na primeira vez que o executável abre uma porta; a resposta é do usuário. Não verificado aqui se a pergunta apareceu.

**Ainda não medido:** PC com celular, rede de visitantes, VPN, BLE e Nearby.

### Laboratório Android (`tools/device-link-lab-android`)

App mínimo e separado (`com.vibedeck.devicelinklab`, "Device Link Lab", ~800 KB), sem dependências além do que o Android oferece: anuncia e procura o mesmo serviço com `NsdManager` e responde o mesmo eco TCP. Tem Host, Find, Stop, Clear e uma opção para segurar ou não o bloqueio de multicast. As linhas aparecem na tela (com o tempo desde o último Host ou Find, e dá para selecionar o texto) e no Logcat (etiqueta `DeviceLinkLab`). Compila offline com o Gradle do projeto (versões do app principal) em 2026-12-02; **ainda não foi instalado nem rodado em aparelho**.

```powershell
cd tools\device-link-lab-android
$env:JAVA_HOME = 'F:\SDK\jdk-17'; $env:ANDROID_HOME = 'F:\SDK\android'
.\gradlew.bat --offline :app:assembleDebug
F:\SDK\android\platform-tools\adb.exe install -r app\build\outputs\apk\debug\app-debug.apk
```

**Medido em 2026-12-02: moto g35 (Android 14) e este PC, mesma rede doméstica, tela ligada, app em primeiro plano.** Instalado com `adb`; pareamento, rede e VPN como estavam.

- **Celular procura, PC anuncia:** achou em **79 ms**, resolveu em 114 ms e o eco IPv4 respondeu em **14 ms**. O celular recebeu só o IPv4 da rede e três IPv6 de link local, e os IPv6 deram timeout (1,5 s cada): tentar por último, ou nem tentar.
- **PC procura, celular anuncia:** o eco respondeu (14 ms), mas **achar o celular foi irregular**: 4,6 s e 12 s nas duas primeiras tentativas. Depois, com o bloqueio de multicast ligado: 9,2 s, 1,6 s e 3,1 s; desligado: 3,1 s, 53 ms e 53 ms. Amostra pequena: **não dá para dizer que o bloqueio ajuda ou atrapalha**, só que a descoberta do celular pelo PC leva de 0 a 12 s. Causa não investigada (as buscas repetidas da `mdns-sd`, a resposta do Android, o Wi-Fi do celular); o app deve **perguntar de novo** em vez de contar com a primeira resposta, e o QR com o endereço evita a espera.
- **"Adeus" do celular:** ao tocar em Stop, o PC viu o serviço sumir em ~1,5 s (o aviso veio 3 vezes).
- **Tela apagada (mesmo celular, anunciando, app em segundo plano, bloqueio de multicast ligado):** o PC achou o celular depois de ~30 s, ~70 s e ~110 s com a tela apagada (152 ms, 1,2 s e 0,8 s) e o eco respondeu em 10 a 16 ms. Isso foi o modo "Dozing" (tela apagada); **não é** a economia profunda de bateria, que só entra depois de muito tempo parado, sem carregar. Não medido: tela apagada por 30 minutos ou mais, celular sem carregar, e outras marcas.
- **Host que some sem avisar (app encerrado à força no celular):** o PC viu o serviço sumir em ~1,3 s, repetido 3 vezes. Provavelmente o serviço de rede do Android desfaz o anúncio quando o app morre (causa não verificada). **Não medido:** queda de energia ou do Wi-Fi do celular, em que ninguém avisa nada e o registro só expira pelo prazo.
- **TV (Smart TV Pro, Android TV 12, armv7 de 32 bits; mesma rede, TV ligada, app em primeiro plano, controlada por `adb`):** a TV achou o PC em **112 ms**, resolveu em 249 ms e o eco respondeu em 18 ms. O PC achou a TV em 1,2 s, 1,1 s e 0,13 s nas três tentativas, com eco de 6 a 31 ms. Com o app da TV encerrado à força, o PC viu o serviço sumir em ~1,2 s. A TV só recebeu o IPv4 da rede do PC. O mesmo APK serve para celular e TV (sem código nativo). **Não medido na TV:** em espera (standby), com a tela desligada, e por muito tempo.
- **O PC anunciou endereços que não devia:** loopback (127.0.0.1, ::1) e interfaces virtuais (172.17.x e 172.23.x) apareceram na lista do próprio PC; o celular, nas respostas que vi, só recebeu o IPv4 da rede. O host deve **anunciar só a interface da rede local**.
  - **Corrigido no laboratório (2026-12-02):** a `mdns-sd` 0.22 tem `disable_interface` e `enable_interface` (com `IfKind`). O laboratório descobre a interface da rota padrão (um socket UDP "conectado" a um endereço qualquer, que não envia nada, mostra qual endereço o sistema usaria), desativa todas, ativa só essa e desativa o IPv6. Resultado: o anúncio passou a ter **só 192.168.x.y** (visto por uma busca sem filtro), com **um** evento de "encontrado" em vez de 4 a 9; PC e TV acharam e conectaram normalmente (TV: 39 ms para achar, eco em 21 ms). `--all-interfaces` desliga o filtro, para comparar. Sem rota (sem rede), só loopback e IPv6 ficam desligados. **Não testado:** trocar de rede com o host rodando (o endereço escolhido vira velho), várias placas reais (Wi-Fi e cabo juntos) e VPN ligada, em que a rota padrão passa pela VPN.
- O firewall do Windows não bloqueou a conexão do celular ao `host` do PC neste teste (não verifiquei se uma regra foi criada).

**Ainda não medido:** rede de visitantes, VPN, hotspot, dois celulares, TV em espera, BLE (no celular e na TV), Nearby, queda de energia ou de Wi-Fi do host, tela apagada por muito tempo e muitas repetições para estatística.

Roteiro (cada linha vira uma anotação de resultado aqui):
1. Celular **Find**, PC `host`: acha o PC? em quanto tempo? o eco responde? quais endereços (inclui interface virtual)?
2. Celular **Host**, PC `find`: o PC acha o celular? o eco responde (firewall do Windows)?
3. Sem o bloqueio de multicast; com a tela apagada por 1 minuto; o host saindo com **Stop** (o outro lado vê "gone"?) e sem avisar (matar o app).
4. Rede doméstica, rede de visitantes, VPN ligada no celular, e o hotspot do celular.
5. Dois celulares: um host e um find, e depois os dois nos dois papéis.
Se algum erro numérico do `NsdManager` aparecer (resolver, anunciar), anotar o código.

### Permissão de rede local no Android (levantamento em 2026-12-02, na [página oficial](https://developer.android.com/privacy-and-security/local-network-permission))

- **Hoje (alvo 36): nada a fazer.** A proteção passa a valer para apps que alvejam o **Android 17 (API 37)**. Apps que alvejam 36 ou menos recebem uma concessão implícita da permissão `ACCESS_LOCAL_NETWORK` (se tiverem `INTERNET`) e mantêm o acesso; a página chama isso de **temporário**. O modo de adesão do Android 16 (`NEARBY_WIFI_DEVICES`) está marcado como obsoleto. Apps que alvejam 36 ou menos **não** devem declarar a permissão nem pedi-la.
- **Quando o alvo subir para 37:** `ACCESS_LOCAL_NETWORK` (grupo "dispositivos próximos") precisa ser declarada e pedida em tempo de execução antes de qualquer acesso à rede local. Se o app já tiver outra permissão do mesmo grupo (por exemplo Bluetooth), a pessoa não é perguntada de novo. Sem a permissão, TCP costuma dar timeout e UDP dá erro de permissão.
- **O que a restrição alcança:** qualquer acesso por soquete a endereços da rede local, incluindo **aceitar conexões de entrada** e UDP de entrada, multicast, mDNS, e resolver nomes `.local`; WebView herda a permissão do app. O `NsdManager` está entre as classes afetadas. **A página não diz** se anunciar (`registerService`) é bloqueado, nem trata de Android TV, nem dá o Android mínimo do seletor do sistema: **verificar com um build de alvo 37 em aparelho**.
- **Alternativa citada:** um seletor de dispositivos do próprio sistema (`DiscoveryRequest` com `FLAG_SHOW_PICKER` e `registerServiceInfoCallback`): a pessoa escolhe o aparelho e o app recebe os endereços sem precisar da permissão. Isso só serve à parte de **procurar**; ainda não sei se serve a um host que aceita conexões.
- **Consequência para o plano:** a tela de pedir permissão entra no fluxo do celular e da TV quando o alvo subir. O pareamento por QR com endereço continua útil, mas o acesso à rede em si também depende da permissão.

### Pareamento e canal seguro (levantamento em 2026-12-02; recomendação, nada no app)

**Fatos levantados**
- **`snow` 0.10.3 (Noise):** atualizada em 2026-12-01, MIT ou Apache-2.0, ~6,8 milhões de downloads recentes. Teve uma auditoria da Trail of Bits paga pela 1Password (li só o resumo; a lista de achados não confirmei) e um aviso de segurança de negação de serviço (contador de nonce) corrigido na 0.9.5. Pure Rust com RustCrypto.
- **`spake2` 0.4.0 (PAKE):** muito usada, **sem auditoria independente** (a documentação diz isso). `cpace` está parada desde 2020. `opaque-ke` 4.0 está ativa, mas é um PAKE "aumentado" (para senha guardada num servidor), mais pesado do que precisamos. `srp` 0.6 é antigo. O grupo de criptografia da IETF recomendou CPace (balanceado) e OPAQUE (aumentado); não confirmei o estado atual como RFC.
- **`rustls` 0.23.45 e `ring`** já estão no app (via `reqwest`). Fazer TLS com certificado fixado exigiria `rcgen` (novo) e um verificador de certificado próprio (API "perigosa"); funcionaria, com mais código e atrito.
- **Guarda das chaves:** o app já tem **DPAPI no Windows** (`protect_secret`) e uma **chave AES no Keystore do Android** (`YouTubeLoginPlugin`, usada hoje para a sessão do YouTube). A chave privada do aparelho seria guardada cifrada por esses mecanismos, o mesmo padrão.

**Verificado no laboratório (`cargo run -- crypto-check`)**
- Handshake `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` entre dois lados no mesmo processo: terminam, cada um conhece a chave estática do outro, o canal transporta dados, e um **segredo errado é recusado**.
- Compila para PC, celular (aarch64) e TV (armv7), só com Rust puro (sem `ring` nem C). Não rodei o handshake nos aparelhos, só compilei.
- Adicionar o `snow` ao `src-tauri` (teste em cópia, arquivos restaurados): **+46 pacotes, nenhuma versão trocada**.

**Recomendação para a primeira fatia (aparelhos do mesmo dono)**
1. **Canal: Noise (`snow`)**, não TLS. É menor, tem chaves estáticas fixadas por natureza e não precisa de certificado. TLS volta a fazer sentido só se houver **convidado pelo navegador** (fase posterior), que exige outro caminho de qualquer forma.
2. **Pareamento por QR de alta entropia, sem PAKE.** O host mostra um QR com um segredo de uso único (128 bits, validade curta) e o endereço; o outro aparelho o lê e o handshake mistura o segredo (`XXpsk3`). Depois os dois **guardam a chave estática um do outro** e as próximas conexões só aceitam essas chaves. Cabe a todos os casos com tela e câmera (celular, TV mostrando o QR); para PC sem câmera, o mesmo segredo pode ser digitado em formato longo (26 caracteres base32).
3. **Cuidado com códigos curtos:** um número de 6 dígitos usado como segredo no Noise **não serve**: quem capturar o handshake adivinha o código offline. Código curto exige **PAKE** (CPace ou SPAKE2, ambos sem auditoria da biblioteca) ou comparação de números nos dois aparelhos, que tem uma armadilha própria (precisa de um compromisso prévio, senão um atacante ajusta as chaves até os números coincidirem). Fica para depois e, quando vier, passa por revisão.
4. Segredo de pareamento: uso único, expira em minutos, poucas tentativas, e some ao primeiro uso.

**Limites e riscos**
- Compor o protocolo (pareamento, fixação de chaves, revogação, reconexão) é projeto nosso, e a biblioteca não o audita. Escrever o protocolo de novo no documento, com testes de ataque (chave desconhecida, segredo reaproveitado, repetição, aparelho revogado), antes de codificar.
- Revogar um aparelho exige o host remover a chave dele; a chave do host trocada obriga a refazer o pareamento.
- O histórico de avisos do `snow` (nonce) mostra que o canal deve **fechar em qualquer erro** e que um pacote inválido não pode derrubar o serviço: testar.

### Protótipo (dois aparelhos Android, separado do app)

Medir: alcance, perda de pacotes e consumo do BLE; conexão pela rede local em redes domésticas, de visitantes e com hotspot; quantos convidados o Nearby aceita; e o que acontece com a música em andamento (inclusive com fone Bluetooth). Usar o build "VibeDeck Dev".

## Mensagens

Pedido, resposta, evento e sinal de conexão ativa, com formato definido e tamanho limitado. Cada pedido tem um identificador.

- O mesmo pedido não é executado duas vezes, inclusive depois de uma reconexão.
- Valores diretos ("tocar", "pausar", "volume 40"), não "alternar" ou "aumentar".
- "Pular" informa o item atual; se ele já mudou, o pedido é recusado.
- Mudanças na fila informam a revisão em que se basearam; revisão antiga é recusada.
- A resposta é aceito ou recusado, com um código de erro que cada aparelho traduz.
- Comando ou formato desconhecido é recusado.

## Falhas e concorrência

- **Verificação de vida (heartbeat):** o sinal de conexão ativa vai em intervalo curto (ponto de partida: a cada ~3 s, resposta em até ~2 s). **3 falhas seguidas** (timeout, não só uma resposta lenta) derrubam a conexão; qualquer resposta zera a contagem. Fechamento limpo ou erro de rede (FIN, RST) derruba na hora, sem esperar as 3. O keepalive do TCP sozinho não serve: demora minutos. Vale nos dois sentidos: o host também solta o convidado que parou de responder e libera os recursos. Estado "reconectando" na primeira falha, "desconectado" só na terceira, sem apagar a fila exibida. Depois de derrubar: voltar à descoberta, com espera crescente entre tentativas, e receber o estado completo ao reconectar. Uma sala vista só pela descoberta (mDNS pode deixar registro velho) é conferida com uma tentativa de conexão antes de aparecer como disponível. Os números são palpites a medir (o custo em bateria do celular e o efeito do Wi-Fi em repouso).
- Sem conexão os botões ficam indisponíveis; comandos não são guardados para depois.
- Na reconexão o estado completo chega antes de qualquer ação.
- Sem resposta, a tela não presume que funcionou.
- Com vários controles, o Player processa um pedido por vez, na ordem de chegada.
- Revogar derruba a conexão na hora.
- Entre versões diferentes funciona o que as duas suportam; se incompatíveis, o app pede atualização.

## Segurança

- MAC, IP e nome do aparelho nunca autenticam (podem ser falsificados).
- Cada aparelho tem a própria chave; a privada não sai dele e fica protegida pelo sistema (Android Keystore; proteção de dados do Windows).
- Desligado por padrão, só na rede local, sem abrir porta para a internet.
- Transporte direto com TLS, sem criar uma API que páginas do navegador possam usar; mesmo assim, toda conexão é tratada como não confiável.
- Lista fechada de comandos, com permissão conferida no Player. Músicas são indicadas só pelo identificador, validado por quem recebe.
- Nunca pela rede: cookies, sessão ou dados da conta, leitura de arquivos, execução de comandos, configurações, instalação de atualização ou endereços arbitrários.
- Limites de tentativas, frequência e tamanho. O dono vê os pareados, quem fez cada ação, e revoga.
- Bibliotecas consolidadas; nada de criptografia própria.

Fica fora do alcance: um aparelho pareado que foi invadido ou roubado age com as permissões dele até ser revogado, e alguém na rede ainda pode derrubar ou bloquear a conexão.

Cada proteção deve virar um teste: chave desconhecida, aparelho revogado, mensagem repetida, comando sem permissão.

## Primeira versão

Parear, ver o que está tocando, tocar, pausar, pular, ajustar o volume e revogar. Um único perfil, **Controle**, para os aparelhos do próprio dono.

## Alpha: marcos

O alpha é o host no desktop e um controle sem tela (CLI) para provar o fluxo de ponta a ponta antes da interface.

1. **Núcleo** (`src-tauri/src/device_link/`, sem rede e sem interface): `protocol` (mensagens, limites, permissões por papel), `pairing` (segredo de uso único, janela de 120 s, 3 tentativas, conteúdo do QR), `session` (handshakes Noise `XXpsk3` para parear e `XX` para reconectar, canal que fecha no primeiro quadro inválido) e `trust` (aparelhos pareados, papéis, revogação). Testes de ataque: segredo errado, reutilizado ou expirado, tentativas esgotadas, quadro repetido, fora de ordem ou alterado, chave desconhecida ou revogada, pacote inválido ou grande demais. **Feito.**
2. **Host**: servidor TCP + mDNS só na interface da LAN (`_vibedeck-link._tcp`, chave pública no TXT `k`), heartbeat, despacho dos comandos para `queue_controller::media_command` e `AudioEngine::set_volume`, estado enviado quando a revisão do player muda. O aparelho se apresenta com o próprio nome e aparece na lista como "<nome> VibeDeck". Desligado até `device_link_start`; os comandos (`device_link_start`, `_stop`, `_open_pairing`, `_answer`, `_devices`, `_revoke`) só existem em build debug no Windows. **Feito**, falta testar de ponta a ponta com um controle real (marco 3).
   Fila (Mix Room): o estado leva uma janela da fila (até 40 itens, 5 antes da faixa atual) e quantos aparelhos estão pareados. Comandos `play_item`, `remove_item` e `move_item` nomeiam o item por posição e id juntos; se a fila andou, o pedido é recusado como `stale_track`. A faixa que toca nunca é removida nem movida (`is_current`). As edições são feitas no Rust, em `AudioEngine::edit_queue` (o mesmo caminho do rádio do YouTube), e a interface adota a fila pelo snapshot, então funcionam com a interface congelada. Não há "adicionar à fila" ainda: exige buscar no host.
3. **Controle e descoberta**: cliente no lab (CLI) e descoberta com NsdManager no Android.
4. **Interface**: QR (mostrar e ler), lista de aparelhos, confirmação no host, tela de controle, textos nos dois idiomas, navegação na TV.
5. **Endurecimento**: interoperabilidade entre plataformas, firewall do Windows, host Android em serviço em primeiro plano por horas.

### Testar o alpha à mão (desktop)

1. Abra o app de teste (`npm run tauri:debug`). No console do WebView (F12): `await window.__TAURI_INTERNALS__.invoke('device_link_start')` liga o host; `await window.__TAURI_INTERNALS__.invoke('device_link_open_pairing')` devolve o código (o texto do QR).
2. Em `tools/device-link-controller`: `cargo run -- pair "<código>"`. No console do app, ouça `device-link-pairing-request` (`window.__TAURI__` não é exposto, então use `await window.__TAURI_INTERNALS__.invoke('plugin:event|listen', ...)` ou simplesmente responda a tempo) e aprove com `invoke('device_link_answer', { approve: true })` em até 60 s.
3. Depois: `cargo run -- watch`, `play`, `pause`, `next`, `previous`, `volume 30`. O controle acha o host por mDNS pela chave que viu no pareamento.
4. `device_link_devices` lista os pareados e `device_link_revoke` (com a chave listada) derruba e bloqueia um aparelho; `device_link_stop` desliga o host.

## A validar

- Pareamento: ver "Pareamento e canal seguro" (Noise com segredo de QR; PAKE só para código curto, depois).
- Android com o app em segundo plano ou a tela apagada.
- Aviso do firewall do Windows e redes que isolam os aparelhos (visitantes).
- Descoberta e transporte: ver a seção própria (BLE, mDNS, Nearby e hotspot) e o protótipo.
- Se o PC pode ser host (anunciar na rede) e se a TV tem BLE utilizável: não conferido.

## Depois

- Fila colaborativa, com perfil de convidado (ver e adicionar músicas, com limite).
- Transferir a reprodução de um aparelho para outro.
- **Modo Comércio:** visualizer no telão com fotos e vídeos do próprio estabelecimento (fila, duração, frequência entre faixas, agenda), gerenciados por um aparelho com permissão própria de mídia; o Player guarda uma cópia e continua sem o Controle. Arquivos grandes precisam de caminho e limites próprios. **Condição:** definir antes a fonte de música. O entendimento atual, ainda não conferido nos termos, é que o YouTube Music pessoal não cobre uso em estabelecimento e que a execução pública pode exigir pagamento à parte (como o ECAD).
- Anúncios do YouTube: pular de outro aparelho, só quando o próprio YouTube liberar e por toque da pessoa, não foi validado (termos e viabilidade). Bloquear, pular sozinho, silenciar ou esconder anúncios fica fora.
