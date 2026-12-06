# Requisitos — App desktop de câmeras (Intelbras MHDX 3108)

Nov 25, 2026 · @Cléo Marques Brasil

## Resumo e veredito

**O app é viável e não precisa de web scraping.** O gravador MHDX 3108 expõe vídeo por RTSP (habilitado, porta 554) e a Intelbras publica uma API HTTP. A recomendação é um app Windows em Flutter com media\_kit.

- O maior ganho de imagem é imediato: usar o stream principal (1080p). No teste, o site abriu a CAM 1 no stream extra (704x480, 320 kbps).
- O segundo ganho é aumentar o bitrate do gravador, hoje em 1024 kbps no stream principal.
- Ainda não testado: conexão RTSP e API HTTP a partir de um programa no PC. É a primeira entrega do roadmap.

## Ambiente levantado no equipamento

Os dados abaixo foram lidos em 25/11/2026 na interface web logada, sem alterar configurações.

| Item | Valor |
| --- | --- |
| Modelo informado pelo aparelho | MHDX 3108, hardware V1.0 |
| Firmware | 4.000.00IB002.17, build de 18/10/2021 |
| Interface web | 3.2.7.83177, HTTP porta 80 |
| HTTPS | Desativado (porta 443) |
| RTSP | Ativado, porta 554 |
| Endereço na rede local | 192.168.3.96 |
| Canais listados | 12 (CAM 1 a CAM 12) |
| Canais 1–8, stream principal | H.265, 1920x1080, 15 fps, 1024 kbps CBR |
| Canal 1, stream extra | H.265, 704x480, 15 fps, 320 kbps CBR |
| Canais 2–8, stream extra | H.264, 704x480, 15 fps, 320 kbps CBR |
| Canais 9–12 | Sem configuração de vídeo retornada |
| Smart Codec (8 primeiros canais) | Desativado |
| Usuário atual | Sem permissão para ler as configurações RTSP sobre TLS e WebSocket |

Só a CAM 1 foi aberta ao vivo. Falta confirmar quais dos outros canais têm câmera instalada.

A [ficha técnica do MHDX 3108-C](https://backend.intelbras.com/sites/default/files/2026-02/Datasheet%20-%20MHDX%203108%20-C.pdf) serve de referência, mas pode ser uma revisão diferente da sua. Ela indica 8 canais BNC + 4 IP, perfil ONVIF S, 64 Mbps de vazão e até 4 Mbps por canal.

## Integração com o gravador

Use RTSP para o vídeo e a API HTTP oficial para o resto. As URLs vêm da [HTTP API V3.59 Intelbras](https://botminio.apps.intelbras.com.br/dvr/HTTP_API_V3_59_Intelbras.pdf), que é genérica: cada uma precisa ser testada neste firmware. A autenticação é HTTP/RTSP Digest.

| Função | Endpoint | Fase |
| --- | --- | --- |
| Ao vivo | `rtsp://IP:554/cam/realmonitor?channel=1&subtype=0` (0 = principal, 1 = extra) | 1 |
| Nomes dos canais | `/cgi-bin/configManager.cgi?action=getConfig&name=ChannelTitle` | 1 |
| Codecs e resolução | `/cgi-bin/configManager.cgi?action=getConfig&name=Encode` | 1 |
| Foto | `/cgi-bin/snapshot.cgi?channel=1` | 2 |
| Reprodução | `rtsp://IP:554/cam/playback?channel=1&starttime=2026_11_25_08_00_00&endtime=2026_11_25_09_00_00` | 3 |
| Buscar gravações | `/cgi-bin/mediaFileFind.cgi?action=findFile` e `action=findNextFile` (há um passo anterior que cria o buscador) | 3 |
| Baixar trecho | `/cgi-bin/loadfile.cgi?action=startLoad` com `channel`, `startTime`, `endTime` | 3 |
| Cor da imagem | `configManager.cgi` com `name=VideoColor` (nome lido no aparelho; URL a confirmar) | 4 |

### O que o site usa por baixo

O player web recebe RTSP encapsulado em WebSocket (`/rtspoverwebsocket`). As demais chamadas são JSON-RPC internas.

| Endpoint interno | Uso observado no código |
| --- | --- |
| `/RPC2_Login` | Login |
| `/RPC2` | Métodos como `configManager.getConfig`, `magicBox.getSoftwareVersion`, `LogicDeviceManager.getCameraState`, `mediaFileFind.findFile` |
| `/RPC2_Loadfile` | Arquivos |
| `/rtspoverwebsocket` | Vídeo no navegador |

Essa interface interna não tem contrato público e pode mudar com o firmware. Use só como plano B. ONVIF (perfil S na ficha técnica) é alternativa se um dia entrar equipamento de outra marca.

## Escopo e requisitos funcionais

O app serve para ver as câmeras de casa, na rede local, em um PC. Ficam fora da versão 1: acesso pela internet, celular, administração do gravador e reconhecimento facial.

Prioridade: P1 = versão 1, P2 = em seguida, P3 = desejável.

| ID | Requisito | Critério de aceite | Prioridade |
| --- | --- | --- | --- |
| RF01 | Cadastrar o gravador (IP, portas, usuário, senha) | Testa a conexão e mostra erro claro | P1 |
| RF02 | Listar canais com os nomes do gravador | Canais sem sinal ficam ocultáveis | P1 |
| RF03 | Grade ao vivo 1, 4 e 9 posições | 8 canais visíveis ao mesmo tempo na grade de 9 | P1 |
| RF04 | Troca automática de stream | Grade usa o extra; câmera ampliada usa o principal | P1 |
| RF05 | Tela cheia e duplo clique para ampliar | Esc volta à grade anterior | P1 |
| RF06 | Reconexão automática | Volta sozinho após queda de rede ou reinício do gravador | P1 |
| RF07 | Layout salvo | Ordem e grade restauradas ao abrir | P1 |
| RF08 | Zoom digital e arraste | Roda do mouse amplia o ponto sob o cursor | P2 |
| RF09 | Foto da câmera | Salva imagem com canal e horário no nome | P2 |
| RF10 | Ajustes locais de imagem | Brilho, contraste, saturação e nitidez por câmera, sem alterar o gravador | P2 |
| RF11 | Reprodução com linha do tempo | Escolhe canal, data e hora e avança no vídeo | P2 |
| RF12 | Exportar trecho | Arquivo reproduzível fora do app | P3 |
| RF13 | Alertas de movimento | Notificação do Windows e destaque da câmera | P3 |
| RF14 | Rodízio de câmeras e ícone na bandeja | Intervalo configurável | P3 |

PTZ fica fora até confirmar se alguma câmera é motorizada. O painel PTZ aparece no site mesmo sem essa confirmação.

## Requisitos não funcionais e segurança

As metas abaixo são propostas, a validar no seu PC.

| ID | Requisito | Meta |
| --- | --- | --- |
| RNF01 | Plataforma | Windows 10 e 11, 64 bits (premissa) |
| RNF02 | Latência ao vivo | Até 1 segundo na rede cabeada |
| RNF03 | Abertura | Primeira imagem em até 3 segundos |
| RNF04 | Desempenho | 8 streams extras com CPU abaixo de 30%, decodificação por hardware |
| RNF05 | Estabilidade | 24 h aberto sem travar nem crescer memória continuamente |
| RNF06 | Transporte | RTSP sobre TCP por padrão |
| RNF07 | Idioma | Português do Brasil |
| RNF08 | Credenciais | Guardadas no cofre do Windows, nunca em texto puro ou em logs |
| RNF09 | Rede | Funciona sem internet e não envia vídeo para fora |
| RNF10 | Erros de login | Para de tentar após falha de senha, para não bloquear o usuário |

### Cuidados no gravador

- Criar um usuário só de visualização para o app.
- Verificar no site da Intelbras se há firmware mais novo que o build de 2021.
- Não expor as portas 80 e 554 na internet. Para ver de fora, usar VPN.

## Melhoria de imagem

Melhore primeiro a fonte; filtros no PC não recuperam detalhe que a compressão descartou.

| Ordem | Ação | Efeito | Custo |
| --- | --- | --- | --- |
| 1 | Ver no stream principal | 1080p em vez de 704x480 | Mais CPU/GPU no PC |
| 2 | Subir o bitrate principal para 2048–4096 kbps | Menos borrão e blocos, também nas gravações novas | Mais espaço em disco |
| 3 | Ajustar a câmera: ângulo, foco, contraluz | Reduz o estouro de luz visto no portão na CAM 1 | Ajuste físico ou no gravador |
| 4 | Escalonamento e nitidez no player (GPU) | Imagem mais agradável em tela grande | Validar na prova de conceito |
| 5 | Contraste adaptativo para cenas escuras ou estouradas | Realça áreas difíceis | Filtro adicional, opcional |
| 6 | Super-resolução por IA em foto parada | Aparência melhor, mas pode inventar detalhes | Não usar como prova de placa ou rosto |

### Disco por bitrate

Cálculo para gravação contínua em CBR, só vídeo, nos 8 canais.

| Bitrate por canal (kbps) | Por canal (GB/dia) | 8 canais (GB/dia) |
| --- | --- | --- |
| 1024 | 11 | 88 |
| 2048 | 22 | 177 |
| 4096 | 44 | 354 |

Com 4096 kbps, os 8 canais somam cerca de 33 Mbps, abaixo dos 64 Mbps da ficha técnica. A capacidade do seu HD não foi levantada.

## Tecnologia e arquitetura

Recomendo Flutter: o player pronto reduz o trabalho mais difícil, que é decodificar e exibir vários vídeos.

| Critério | Flutter | Rust |
| --- | --- | --- |
| Vídeo | [media\_kit](https://pub.dev/packages/media_kit) (libmpv/FFmpeg), com aceleração por GPU | [retina](https://lib.rs/crates/retina) recebe RTSP; decodificar exige FFmpeg, GStreamer ou libmpv |
| Interface | Rápida de construir | Viável (ex.: egui), com mais trabalho de integração |
| Controle de filtros | Limitado ao que o libmpv expõe no player | Total sobre os quadros |
| Esforço estimado | Menor | Maior |
| Quando escolher | Quer usar logo | Quer processamento próprio de imagem ou aprender Rust |

&#91;embedded content: arquitetura proposta do app\]

Se a prova de conceito mostrar filtros insuficientes, um módulo nativo em Rust pode entrar depois no motor de vídeo.

## Roadmap, riscos e pendências

Comece pela prova de conceito; ela decide a tecnologia antes de qualquer tela.

1. **Fase 0, prova de conceito:** abrir o RTSP no VLC, depois em um app mínimo com 8 streams; medir latência e CPU; testar `snapshot.cgi` e um filtro de nitidez.
2. **Fase 1, ao vivo:** RF01 a RF07.
3. **Fase 2, imagem:** RF08 a RF10.
4. **Fase 3, gravações:** RF11 e RF12.
5. **Fase 4, extras:** RF13, RF14 e ajustes de cor no gravador.

| Risco | Mitigação |
| --- | --- |
| Endpoint da API não funcionar no firmware de 2021 | Testar na fase 0; plano B pelo RPC interno |
| H.265 pesado ou instável com 8 canais | Stream extra na grade; decodificação por hardware |
| Usuário sem permissão para alguma função | Ajustar permissões do usuário do app |
| Atualização de firmware mudar comportamento | Isolar o acesso ao gravador em uma camada própria |
| Limite de vazão com site, celular e app juntos | Abrir apenas os streams visíveis |

### A confirmar

- [ ] Quantas câmeras estão instaladas e se alguma é IP ou motorizada.
- [ ] Sistema do PC, processador e placa de vídeo.
- [ ] Capacidade do HD e quantos dias de gravação você quer manter.
