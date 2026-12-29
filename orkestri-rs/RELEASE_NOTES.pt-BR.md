# Release notes (Portuguese)

The same sections as `RELEASE_NOTES.md`, in Brazilian Portuguese: the "O que há de novo" panel shows these while the
app is in Portuguese, and the English ones while it is in English (a version missing here falls back to English).
`tools/release.ps1` signs both into the update and refuses a release whose section is missing from either file. Same
format: `## <version> (<yyyy-mm-dd>)`, the parts keep their English headings (`### New`, `### Fixes`,
`### Extensions`; the panel names them in the app's language), an extension bullet is `- <id>: <one line>`.

## 0.1.198 (2026-12-29)

### New
- O Lead vê todos os terminais, deste PC e dos seus outros conectados, sem digitar em nenhum e sem abrir os workspaces. Pergunte como as coisas estão, ou peça para mandar mensagens, abrir terminais, ligar, desligar e dividir trabalho entre os PCs. Os outros precisam desta versão, conectados com controle total.
- 24/7, no painel do Lead e no celular: ele anota o que você pediu para acompanhar e acorda sozinho quando um terminal termina, para ou pergunta algo, e a cada 20 minutos. Sozinho, ele só escreve para terminais no automático; para um no manual, ou para abrir, ligar ou desligar um, pede sua confirmação. Funciona com o Orkestri aberto neste PC, acorda no máximo 12 vezes por hora e, sem nada anotado, não gasta nada.
- Escolha a IA do Lead: Claude Code ou Codex, com assinatura ou chave de API; Hermes, com a conta que você configurar nele; um modelo no seu PC (Ollama, LM Studio) ou qualquer servidor compatível com a OpenAI. As chaves ficam criptografadas para o seu usuário.
- Responsabilidades e os painéis delas (mods) vão de um computador seu para outro e ficam lá, prontos para usar. Configurações › Agentes › Responsabilidades: "Enviar para…" na responsabilidade ou no mod escolhido. Os botões no alto mostram o que cada computador conectado tem: baixe para este PC ou escolha daqui o mod que os terminais mostram lá. Se o outro já tem uma com o mesmo nome e conteúdo diferente, o Orkestri pergunta antes de substituir. Os dois computadores precisam desta versão, e você precisa de controle total do outro.
- Num terminal de outro computador, a lista de responsabilidades (na edição dele e no menu `@`) mostra as de lá e depois as que só existem neste. Escolher uma sua leva ela para lá e já coloca no terminal.

## 0.1.197 (2026-12-29)

### Fixes
- Um workspace de outro computador abre onde você parou nele, mesmo depois de fechar o Orkestri. Na primeira vez, abre onde o dono está olhando. Antes podia abrir num canto vazio, longe dos terminais.

## 0.1.196 (2026-12-29)

### Fixes
- Um terminal de outro computador não fica mais pulando enquanto você digita. O computador dono do terminal, parado com ele selecionado, retomava o tamanho dele a cada tecla. A correção vale quando o computador dono do terminal está atualizado.

## 0.1.195 (2026-12-29)

### New
- Todo terminal que você cria começa no modo automático. Só começa no manual o que foi aberto por outro terminal, e ele pede sua confirmação para abrir mais. Os terminais que você já tinha seguem a mesma regra: na primeira vez que esta versão abre, os seus passam para o automático e os abertos por outros ficam como estavam. Depois disso vale o que você escolher.
- As skills do Orkestri explicam aos agentes em que modo cada terminal começa.

## 0.1.194 (2026-12-29)

### New
- As notas têm atalhos para linhas inteiras. Alt+↑ e Alt+↓ movem a linha, ou todas as linhas selecionadas, com o que está dentro delas. Shift+Alt+↑ e Shift+Alt+↓ duplicam, e Ctrl+D também. Ctrl+Shift+K apaga.
- Os terminais que outro terminal abre, e os chamados pelo menu `@`, ficam alinhados no formato que você escolher: coluna descendo, linha, grade ou círculo. Eles desviam do que já está no canvas e ocupam de novo o lugar de um que saiu. Uma opção nova dá a todos o tamanho padrão dos terminais. Configurações › Geral › Tela › Padrões dos itens › Terminais.
- Os painéis que os agentes deixam sobre o terminal (`orkestri mod`, como o do DevOps Review) agora aparecem no celular, com cores, gráficos e animações: dentro do terminal, com um botão para ir à conversa e voltar, e no card do canvas.
- Workspaces de outro computador mostram a lua quando estão descansando, e o menu deles descansa e acorda daqui. Em "Mostrar Terminais", um terminal desligado também tem a lua: toque nela para ligar.
- No celular dá para ligar e desligar terminais e workspaces inteiros. Segure o terminal ou o workspace, ou toque no nome do terminal dentro da conversa. O mesmo menu muda o nome do terminal.
- Na lista do celular, os terminais recrutados ficam recolhidos dentro de quem os chamou, com quantos estão trabalhando e quantos têm pergunta.
- Todo terminal pode abrir outros agora; não existe mais o Maestro. No lugar há dois modos. No manual, o terminal pede e um aviso mostra o comando com Abrir, Recusar ou Abrir e deixar no automático. No automático, ele abre sozinho. Os que eram Maestro ficam no automático e os outros no manual. Troque no menu do terminal, na edição dele ou pelo celular.
- O pedido para abrir um terminal também chega no celular e no outro computador que está com o espaço aberto, e pode ser respondido de lá.

### Fixes
- Uma lista numerada na nota continua em ordem quando um item vai para o começo.

## 0.1.193 (2026-12-28)

### Fixes
- Fotos enviadas do celular para um terminal chegam. Elas eram recusadas com "only text segments are delivered in this version"; os outros arquivos já funcionavam.
- Quando uma mensagem do celular não pode ser enviada, os anexos ficam no campo para tentar de novo.
- Fora de casa, um computador volta a ser encontrado depois que uma conexão com ele falha. Ele podia anunciar um endereço errado, e os outros computadores e o celular o procuravam no lugar errado. Atualize o computador em que os outros entram.

## 0.1.192 (2026-12-26)

### Fixes
- No Linux, as conversas do Claude Code voltam quando o Orkestri é aberto de novo. Ao fechar, ele as esquecia. Vale a partir da primeira vez que você fechar esta versão: a própria atualização ainda fecha com a antiga.

## 0.1.191 (2026-12-26)

### Fixes
- Os computadores conectados entre si (coop) se acham de qualquer rede: fora de casa, no 5G, em outro Wi-Fi. Antes, a primeira tentativa pela internet parava a conexão até abrir o Orkestri de novo. Atualize todos os computadores.
- Um computador já conectado antes volta sozinho, com a mesma conexão: não precisa parear de novo quando ele volta para a rede. A lista diz quem está conectado e quem está reconectando.
- O acesso de fora de casa se recupera sozinho depois de uma queda longa da internet, e funciona em redes cujo DNS não acha o endereço.

## 0.1.190 (2026-12-24)

### New
- O Orkestri Wire no celular abre os workspaces de outros computadores conectados ao seu PC: canvas, terminais, notas e portais, sem mudar o que o PC mostra. Cada um traz o nome do computador dele.

### Fixes
- Com a Ponta da conexão em Onde soltar, a conexão fica onde você soltou também no espaço compartilhado e nos cards de um grupo. A linha não passa mais por trás do card em que termina.

## 0.1.189 (2026-12-24)

### Fixes
- Mover o canvas pelo trackpad não trava nem sai deslizando mais quando um terminal ou outro card passa embaixo do cursor.

## 0.1.188 (2026-12-24)

### Fixes
- O espaço compartilhado mostra a etiqueta da responsabilidade e os mods dos terminais também no outro computador. Os dois computadores precisam desta versão.

## 0.1.187 (2026-12-23)

### New
- Os mods têm um tamanho padrão só deles, separado do dos terminais: clique direito no mod, Padrões para Novos Elementos, Usar Este Tamanho nos Mods; ou em Configurações, Padrões dos itens, Terminais.

### Fixes
- O botão direito no terminal volta a abrir o menu depois que você sai de um espaço com portal mantido em segundo plano.

## 0.1.186 (2026-12-23)

### New
- As extensões agora se atualizam sozinhas quando o Orkestri abre. A que estiver em uso espera a próxima abertura, e a que pedir uma permissão nova continua esperando seu OK na Loja.
- OpenRouter, GitLab, Airflow e Stripe agora se ajustam ao tamanho do card: em coluna quando ele é estreito, lado a lado quando é largo.

### Fixes
- No modo foco e na tela toda, o X agora só sai do modo. No modo fácil, ele fecha só o painel, ou volta para o canvas quando só há um. O terminal não é mais apagado.

### Extensions
- orkestri.openrouter: OpenRouter 1.2 mostra de cara quanto você gastou hoje e quanto sobra, e depois onde foi o gasto.
- orkestri.gitlab: GitLab 1.2 abre no pipeline mais novo e, quando ele falha, um botão mostra por quê.
- orkestri.airflow: Airflow 1.2 tem uma lista mais simples e, quando uma execução falha, um botão abre o log da tarefa que quebrou.
- orkestri.stripe: Stripe é nova: vendas de hoje, saldo, assinaturas e últimos pagamentos em um card. Ela só lê, não mexe em nada.

## 0.1.185 (2026-12-23)

### New
- Computadores: uma tela nova mostra qual computador abre os espaços de qual e acha outros Orkestri na mesma rede. Abra nos dois, confira se o número é igual e confirme: não precisa de link.
- Espaços compartilhados: toda vez que a caixa abre já tem um link novo, com um botão para gerar outro.

### Fixes
- Espaços compartilhados: quando o link já foi usado ou o outro computador não responde, o Orkestri agora avisa na tela. Cada link entra em um computador só.
- A atualização não fica mais presa em "Instalando" quando um programa da versão anterior ainda está aberto.

## 0.1.184 (2026-12-23)

### Fixes
- Espaços compartilhados: o link funciona também quando a porta 7787 do computador está ocupada ou reservada pelo Windows; o Orkestri usa outra sozinho.
- Espaços compartilhados: se nenhuma porta abrir, a janela do convite avisa em vez de dar um link que ninguém consegue usar.

## 0.1.183 (2026-12-23)

### New
- Espaços compartilhados: clique com o botão direito num computador da barra lateral para dar a ele o nome que quiser.

### Fixes
- Espaços compartilhados: dois computadores com o mesmo nome não se juntam mais em um só na barra lateral.
- Espaços compartilhados: o modo simples também lista os que você ainda não abriu, com "Abrir".

## 0.1.182 (2026-12-22)

### New
- O canvas se move e dá zoom com suavidade no trackpad; no Linux ele também continua deslizando depois que você solta os dedos.
- A barra lateral junta os espaços de cada computador conectado sob o nome dele; clique no nome para recolher.
- Solte arquivos do explorador no canvas, num terminal ou numa nota.

### Fixes
- Espaço compartilhado: no modo simples os terminais se ajustam ao painel, e o modo fica guardado ao reabrir o Orkestri. Atualize os dois computadores.
- Espaço compartilhado: selecionar texto num terminal copia para o seu computador, também no Claude Code e no Codex.
- Espaço compartilhado: imagens e arquivos vão para o outro computador pelo Colar do botão direito, em notas e checklists, e as imagens da nota aparecem nos dois.
- Espaço compartilhado: o terminal não fica mais cortado à direita no outro computador.
- Espaço compartilhado: o `@` do terminal lista as conexões. Atualize os dois computadores.
- Linux: a pinça no trackpad dá zoom no canvas.

## 0.1.181 (2026-12-22)

### New
- As notas agora são escritas em blocos: a primeira linha é um título grande e os sinais de Markdown não aparecem.
- Digite `/` na nota para escolher um bloco: título, lista, tarefa, recolhível, citação, destaque, código, divisor, imagem ou arquivo.
- Selecione um texto para abrir a barra com negrito, itálico, sublinhado, riscado, código, link e cores.
- Ao lado de cada bloco, o `+` cria outro e a alça move o bloco ao arrastar ou abre as opções. Tab coloca um bloco dentro do outro.
- Uma nota nova já abre pronta para digitar, sem clicar.
- Os portais aparecem no espaço compartilhado: a nova permissão "Portais" deixa a pessoa ver e usar as páginas, mesmo com você em outro espaço ou com a janela minimizada. Atualize os dois computadores.
- A pergunta antes de excluir um card tem "Não perguntar novamente".

### Fixes
- Espaço compartilhado: imagens e arquivos colados do seu computador chegam no outro (terminal, chat e canvas), e copiar, recortar e colar funcionam nos portais. Atualize os dois computadores.
- Linux: o uso do Claude volta a aparecer ao lado do uso do Codex.
- Linux: a pergunta antes de encerrar pode ser desligada na própria pergunta.
- Apagar uma nota de um fichário não pergunta mais quando a confirmação está desligada.
- Linux: o terminal comum se chama "Terminal" em vez de "Shell".

## 0.1.180 (2026-12-21)

### Fixes
- O Orkestri abre num Windows recém-instalado: não pede mais o VCRUNTIME140.dll (o runtime do Visual C++ agora vem dentro do app).

## 0.1.179 (2026-12-20)

### New
- Coop: abra em outro computador um workspace que roda neste, ao lado dos workspaces de lá. Terminais, agentes, notebooks, arquivos e páginas continuam rodando aqui; lá você vê tudo ao vivo, digita e trabalha. Configurações › Wire › Coop pareia outro computador seu; botão direito em um workspace › Compartilhar convida alguém.
- Você escolhe o que cada pessoa pode fazer, por workspace: só ver, escolher (canvas, terminais, notebooks, arquivos) ou controle total. Dá para mudar ou desconectar a qualquer momento.
- O ponteiro de cada pessoa aparece no canvas com o nome dela.

### Fixes
- Um programa anexado a um checklist abre a pasta dele; o clique não o executa mais.

## 0.1.178 (2026-12-18)

### Fixes

- Notebook: uma tabela escrita com `print` (colunas alinhadas, um DataFrame do pandas impresso) também aparece como tabela, não só a mostrada com `display(df)`.

## 0.1.177 (2026-12-18)

### Fixes

- Notebook: no menu do `@`, → abre as células do notebook e ← fecha (só o clique na setinha abria).

## 0.1.176 (2026-12-18)

### New

- Arquivo: os cards guardados voam para dentro da caixa, que dá um pulo; o arquivo virou um painel pequeno de cápsulas flutuando, com o contorno dos cards. Arraste uma para fora e ela cresce no tamanho real sob o ponteiro; clique e ela volta no meio da tela.
- Notebook: o que as células calcularam sobrevive ao fechar o Orkestri: depois de cada execução as variáveis do kernel são salvas e um kernel novo as carrega de volta (módulos, conexões e as funções das células não ficam: essas células rodam de novo). Reiniciar o kernel ou apagar o notebook apaga o que foi salvo.
- Responsabilidades: o tamanho que você dá ao terminal de uma responsabilidade fica guardado, e o próximo recrutado com ela (e o painel dele) abre nesse tamanho.

### Fixes

- Os agentes voltam com a conversa de novo depois que o Claude Code se atualiza sozinho com o Orkestri aberto (ele renomeia o próprio arquivo e o Orkestri achava que o agente tinha saído e esquecia a conversa).
- As conversas do Claude Code e do Codex voltam depois de desligar o Windows com o Orkestri aberto.
- Um agente fechado antes de você escrever qualquer coisa abre de novo como agente, não mais só como terminal. Quando não dá para identificar a conversa, o agente abre em uma nova e o card avisa.
- A lista de shells, monitores e subagentes ao lado do terminal (e no celular) mostra só o que está rodando.
- O Codex não se atualiza mais quando um terminal abre ele, o que deixava o terminal sem o agente. Rode `codex update` quando quiser atualizar.

## 0.1.175 (2026-12-17)

### New

- OpenRouter 1.1: o gasto de hoje contra o limite da chave num relance: um anel que fica amarelo e vermelho, quanto sobra, quando zera (o dia do OpenRouter começa à meia-noite UTC, 21:00 em Brasília) e em quanto o dia fecha nesse ritmo; blocos da semana, dos créditos (quantos dias eles duram no seu ritmo) e dos pedidos grátis; com a chave de gerenciamento, uma barra por dia dos últimos 30 dias. Chaves, modelos e modelos fixados se recolhem.
- Airflow 1.1: totais no topo que filtram (ativas, rodando, com falha, pausadas), as DAGs que pedem atenção primeiro, cada uma com as últimas execuções em barrinhas coloridas e a última e a próxima como "há 5 min", "em 2 h"; uma DAG mostra a taxa de sucesso, a duração média e a próxima execução acima da grade. Sem conexão, ensina a subir um Airflow de teste com o Docker.
- GitLab 1.1: a saúde do projeto no topo: quantos dos últimos pipelines passaram, uma barra para cada um, e o estado do mais novo.
- Os cards das extensões usam o tema do Orkestri: as páginas do OpenRouter, do Airflow e do GitLab pegam as cores dele e acompanham a troca de tema. Os cards do Airflow e do draw.io abrem sem a barra de endereço, do tamanho dos outros cards de extensão.

## 0.1.174 (2026-12-17)

### New

- Notebook: a célula rodando mostra isso: uma energia na cor do tema gira pela borda até terminar; a seta para a próxima célula acende uma vez, na passagem.
- Notebook: no modo personalizado as células ficam onde você soltar (as setas acompanham, dobrando em ângulo reto); o botão de colunas organiza de novo.
- Notebook: o botão de expandir da célula abre ela grande por cima do canvas (Esc volta); clicar numa imagem do resultado mostra ela grande.
- Notebook: uma tabela no resultado (um DataFrame do pandas mostrado com `display(df)` ou como última linha da célula) aparece como tabela.
- Notebook: a imagem no resultado cabe na célula e aparece desde o topo (ficava cortada).
- Notebook: na imagem grande a roda do mouse dá zoom e arrastar move; ← → (ou as setas dos lados) passam por todas as imagens do notebook.
- Notebook: caneta e laser por cima da imagem grande, em quatro cores: a caneta fica (com desfazer e limpar, enquanto o Orkestri estiver aberto), o laser brilha e some.
- Notebook: soltar uma conexão em qualquer lugar do notebook (entre as células, na barra) liga o notebook inteiro.
- Menu `@`: o item Notebook tem uma setinha que mostra as células embaixo, para citar uma só; o Notebook sozinho continua citando todas.

## 0.1.173 (2026-12-17)

### Fixes

- Modo chat: os visuais novos voltam a seguir as cores do tema, e cada um tem a sua barra de envio: pílula flutuante com enviar redondo (Mensagens), campo com borda na cor de destaque e enviar quadrado (Foco), campo sublinhado com brilho e enviar em pílula (Minimal), prompt `❯` em fonte mono (Terminal).

## 0.1.172 (2026-12-17)

### New

- Modo chat: agora são cinco visuais, cada um com cara própria: Bolhas, Mensagens (claro, cartões com nome), Foco (lilás, a resposta num painel largo), Minimal (creme, pílulas pequenas) e Terminal; os claros trazem o próprio papel, campo de mensagem junto. Escolha no Editar › Aparência do terminal.
- Notebooks: código Python colorido (palavras-chave, textos, comentários, números) e autocompletar vindo do próprio kernel, com as variáveis que as células criaram: Ctrl+Espaço, Tab depois de uma palavra ou um ponto abre a lista (setas, Enter). O autocompletar precisa da extensão Jupyter 1.3.0.
- Notebooks: o @ de um terminal cita o notebook uma vez só ("Notebook"), não cada célula; o agente lê ele inteiro com `orkestri see "Notebook"`.

### Fixes

- Modo chat: o zoom do canvas aumenta e diminui o chat junto com o card, como qualquer card, em vez das mensagens crescerem dentro dele.
- App do celular: os avisos do Claude Code sobre ele mesmo ("Auto-update failed… claude doctor") não aparecem mais como mensagem no chat.
- Orkestri Wire: um computador sem o cloudflared não fica mais só na rede de casa; Ajustes › Wire oferece instalar com um botão, e o app do celular passa a achar o PC fora de casa.

## 0.1.171 (2026-12-17)

### New

- Notebooks: a barra do notebook esconde o código de todas as células (só os resultados); um olhinho em cada célula mostra ou esconde o dela.
- Notebooks: grade perfeita (todas as células do mesmo tamanho) com cadeado (travado, redimensionar uma redimensiona todas; aberto, redimensionar uma vira personalizado); toda a borda do notebook redimensiona; células soltas voltam a se juntar no notebook; mais espaço entre células e linhas, setas no meio, um + ao lado da última célula adiciona outra, ligar a qualquer célula liga o notebook inteiro, e a que chega na célula que roda anda como uma mensagem numa conexão.
- Descanso: espaço, terminal, página ou janela de app descansando mostra o próprio fundo mais escuro com "Em descanso" na cor de destaque do tema, e desliga e liga como uma TV antiga.

### Fixes

- Notebooks: cada célula guarda o próprio tamanho; redimensionar uma só empurra as que vêm depois dela na mesma linha, nunca atravessa outra e não faz mais o layout piscar.

## 0.1.170 (2026-12-16)

### Fixes

- Notebooks: arrastar uma célula move o notebook inteiro, com as células no lugar; dá para redimensionar uma célula lá dentro de novo; células dinâmicas não piscam mais entre duas alturas.

## 0.1.169 (2026-12-16)

### Fixes

- Notebooks: o canto inferior direito redimensiona todas as células nos dois sentidos; setas maiores que não se embaralham ao arrastar uma célula; selecionar o notebook mostra a barra dele (rodar tudo, tamanho do texto, dinâmico, colunas, exportar, separar, apagar).

## 0.1.168 (2026-12-16)

### Fixes

- Notebooks: puxar a borda direita acompanha o mouse com qualquer número de colunas; a borda inteira pode ser puxada; a parte vazia do quadro move o notebook; a barra continua usável com zoom afastado.
- Notebooks: setas mais grossas, e a que chega na célula que está rodando acende e leva uma luz andando.

## 0.1.167 (2026-12-16)

### New

- Os painéis dos agentes ganharam uma biblioteca visual: linhas e colunas como no CSS, textos, ícones, barras e anéis de progresso, gráficos, degradês, sombras e animações (`orkestri mod help`).
- Configurações › Agentes › Responsabilidades mostra os painéis de cada responsabilidade como prévias: clique em um para escolher, o x apaga.
- Um agente lê e reescreve o prompt da própria responsabilidade com `orkestri prompt`; o AGENTS.md e o CLAUDE.md dela acompanham.

## 0.1.166 (2026-12-16)

### New

- Os painéis dos agentes ficam salvos na responsabilidade: Configurações › Agentes › Responsabilidades escolhe qual os terminais dela mostram, ou apaga um.

### Fixes

- Codex: selecionar texto funciona (o arraste vai para o Codex, que seleciona; Shift+arraste seleciona no Orkestri).
- Desenhos: Ctrl+C e Ctrl+V duplicam e Ctrl+Z / Ctrl+Shift+Z desfazem e refazem qualquer mudança; um texto cresce com o tamanho da fonte.

## 0.1.165 (2026-12-16)

### New

- Notebooks: uma ligação só de um terminal para o notebook, não uma por célula; apertar a barra seleciona o notebook, arrastar move e a borda direita alarga, tudo enquanto você arrasta; "Cards soltos" (e "Mostrar como notebook" no menu da célula) escolhe se células ligadas viram notebook; um notebook novo usa as colunas que você escolheu por último.

### Fixes

- Uma célula dinâmica dentro de um notebook não pisca mais.
- Uma atualização baixada é instalada mesmo quando um programa deixa a pasta do Orkestri aberta.

## 0.1.164 (2026-12-16)

### Fixes

- A atualização não para mais em "Instalando": um programa aberto pelo Orkestri (o Handy, do ditado) deixava a pasta da instalação em uso.

## 0.1.163 (2026-12-16)

### New

- Notebooks: as células de um pipeline ficam num notebook só, em ordem, com uma seta de cada uma para a seguinte; a barra dele roda tudo, escolhe quantas colunas ele tem e o move, e a borda direita alarga as células. Redimensionar uma célula reorganiza as outras enquanto você arrasta.
- Painéis dos agentes: um agente mostra o que importa para a função dele (o que passou e o que falhou, o progresso, um veredito) num painel sobre o terminal, com `orkestri mod`; a barra do terminal alterna entre o painel e a tela.
- Modo chat: quatro visuais (Bolhas, Cartões, Compacto, Terminal), escolhidos no Editar do terminal.
- Dinâmico ou fixo vale para todos os cards do mesmo tipo até você mudar.

### Fixes

- Notas: enquanto você escreve, negrito, itálico, riscado e títulos já aparecem formatados, com os sinais só na linha em que você está.
- Portais criados sem escolha (um endereço colado, a página de uma extensão) usam o motor escolhido em Configurações › Dados (Servo).
- Modo chat: o zoom do canvas não muda mais o tamanho do texto.

### Extensions

- orkestri.gitlab: GitLab, os pipelines de um projeto ao vivo e os merge requests.
- orkestri.airflow: Airflow, DAGs, execuções, disparar, pausar e logs.
- orkestri.openrouter: OpenRouter, limites e uso das chaves e uso por modelo.
- orkestri.dbeaver: DBeaver Community num card.

## 0.1.162 (2026-12-16)

### Fixes

- O Jupyter funciona logo depois de instalado: com a Warp instalada, as células diziam "O Jupyter não está pronto" e não rodavam nada.

### New

- O "Importar notebook (.ipynb)" saiu do menu Adicionar do canvas: virou um botão na entrada do Jupyter na Loja.

## 0.1.161 (2026-12-16)

### Fixes

- O app não fecha mais quando um agente escreve uma resposta muito longa num modo chat estreito (ou quando aparece uma imagem muito alta).

## 0.1.160 (2026-12-14)

### New

- Modo chat: as mensagens do agente começam com o ícone do terminal ao lado e o nome dele em cima.

### Fixes

- Modo chat: as perguntas do Claude Code voltaram a mostrar as bolinhas (dá para trocar de pergunta) e o "Type something else" abre o campo para digitar a resposta.

## 0.1.159 (2026-12-14)

### Fixes

- O modo chat não diminui mais a letra quando o canvas está com zoom out: continua legível, com menos palavras por linha.

## 0.1.158 (2026-12-14)

### New

- Os agentes podem criar o próprio card Fluxo de imagens: `orkestri card create imageFlow "Nome"` cria um do lado deles, ligado.

## 0.1.157 (2026-12-14)

### New

- Modo chat: o tamanho do texto do chat de um terminal se ajusta no Editar › Aparência › Chat dele (o das Configurações até mudar).
- Configurações › Dados › Portais: "Motor dos novos portais" (Chromium ou Servo), enquanto a extensão Servo está ligada.

### Fixes

- Modo chat: a mensagem do agente com formatação (código no meio, negrito) agora termina o balão junto com o texto, como as simples.

## 0.1.156 (2026-12-11)

### New

- Player de música: a barra de progresso pode ser clicada ou arrastada para avançar ou voltar, e tem um controle de volume do lado (Spotify: o volume do aparelho; o que toca no PC: o volume daquele app; YouTube Music: o do player).

### Fixes

- Um dropdown que ficou aberto quando o campo dele sumiu (o Motor do formulário do portal, ao remover a extensão Servo) não impede mais os outros dropdowns de abrirem.

## 0.1.155 (2026-12-11)

### Fixes

- Orkestri Wire: até 4 aparelhos ao mesmo tempo (eram 2): o tablet não toma mais o lugar do celular.
- Orkestri Wire (app do celular): o aparelho pareado uma vez fica pareado: ele guarda a própria chave, então reiniciar o PC, um endereço novo do túnel ou um código de acesso novo não pedem mais o QR code de novo (só o Desconectar).

## 0.1.154 (2026-12-10)

### New

- Sem nada tocando, a pílula da música fica no canto como uma nota: um clique faz ela crescer até a pílula e o player sobe.

### Fixes

- Orkestri Wire (app do celular): quando o PC não responde, a tela diz por quê em cada endereço (o DNS da rede não acha o nome, sem resposta, recusou, código HTTP) e indica o DNS privado quando a causa é o DNS da operadora.
- Orkestri Wire: depois que o PC reinicia, o celular fora de casa acha ele de novo: o endereço novo do PC é postado até chegar (era tentado uma vez só, logo no início, e se perdia quando a rede ainda não estava pronta).
- Orkestri Wire: o card arrastado no celular fica exatamente onde o dedo soltou (o escorregão do dedo ao levantar não empurra mais ele pra cima), e ele não encolhe mais de volta ao ser solto.

### Extensions

- orkestri.figcraft: FigCraft 0.20.0 (emoji colorido, placas de vídeo sem D3D12 de novo); a porta de controle só aceita os agentes do próprio card, por um token.

## 0.1.153 (2026-12-09)

### New

- Orkestri Wire: adicione uma foto a um checklist pelo celular (o botão de imagem ao lado do +); as fotos do checklist aparecem no celular, e um toque abre a foto inteira.
- Orkestri Wire: o card de um terminal no canvas do celular mostra a conversa como o modo de chat do PC, as respostas do agente em balões com código e negrito.
- Orkestri Wire: o canvas de cada espaço abre como você deixou (zoom e lugar), no espaço e na aba em que você estava.
- Orkestri Wire: os subagentes e shells em segundo plano de um terminal ficam num chip de robô (quantos, quantos rodando); um toque abre a lista.
- Orkestri Wire: quando nem a rede de casa nem o túnel respondem, o app do celular também tenta o endereço NetBird (ou Tailscale) do PC, se o celular estiver com ele ligado.

### Fixes

- Orkestri Wire: trocar de 5G para Wi-Fi (ou o contrário) não deixa mais o app do celular preso na tela de parear ou em "o PC não respondeu": o app continua o mesmo aparelho pareado em qualquer endereço do PC, tenta de novo sozinho a cada poucos segundos e procura de novo quando você abre.
- Orkestri Wire: o túnel de fora de casa volta sozinho quando cai, e o celular acha o novo endereço.
- Marcar um item do checklist pelo celular mantém as fotos do item no PC.
- Chat do Orkestri Wire: o "Brewed for 4m 13s" do Claude Code aparece pequeno embaixo da resposta, o recap não aparece mais, e uma ferramenta rodando não pisca mais dentro da sua mensagem.

## 0.1.152 (2026-12-09)

### New

- A lista que o número de terminais de um espaço abre mostra os terminais trabalhando em cima, depois os que aguardam você, e os desligados embaixo.
- O tema Personalizado do terminal funciona: escolha qualquer cor de fundo, e uma foto, animação ou vídeo atrás do texto.
- Servo, um motor web que não é o Chromium, para os portais: instale a extensão Servo na loja e escolha Motor: Servo no Editar do portal. Você e os agentes usam a página como em qualquer portal.

## 0.1.151 (2026-12-08)

### New

- Configurações > Dados > Portais > Navegador dos novos portais: escolha como os sites veem o navegador de um portal novo (Firefox, Chrome, Edge...); os portais que um agente abre também seguem essa escolha.

### Fixes

- A resposta de um agente a uma mensagem assíncrona agora chega no terminal que perguntou: o loop do DevOps review segue rodada após rodada até aprovar, sem você precisar repassar mensagens.
- Um portal aberto por um agente usa o login e o navegador escolhidos para o perfil, em vez do padrão simples.

## 0.1.150 (2026-12-08)

### New

- Tamanho do texto do chat: Configurações > Geral > Texto do chat aumenta ou diminui as conversas no modo de chat.

### Fixes

- Os shells, subagentes e monitores de um terminal saem da aba Tarefas como ativos quando terminam, também quando terminam com o agente ocupado.
- O botão de parar da aba Tarefas para o shell, subagente ou monitor como o /tasks do próprio Claude Code, sem mandar mensagem ao agente.
- O modo chat não deixa mais o app lento com vários terminais abertos: uma conversa longa é montada uma vez, não a cada quadro.
- Um Claude Code instalado dentro do WSL agora também é acompanhado: aba Tarefas, chat e medidor de tokens funcionam como no Windows.

## 0.1.149 (2026-12-08)

### New

- O menu `@` lista suas responsabilidades: escolha uma e depois o agente que vai cumpri-la, e um terminal com essa responsabilidade abre ao seu lado, conectado e mencionado.
- O modo fácil mostra o modelo e o esforço do agente no rodapé do chat; no Claude Code, clique para trocar qualquer um dos dois, e no Codex ele abre o seletor de modelo do próprio Codex.

### Fixes

- As pills que iniciam um agente pelo chat do terminal têm o nome alinhado com o logo, e "Continuar no PowerShell" abre o shell limpo.
- Os agentes voltam a usar os portais: ler e clicar numa página não respondiam nada desde a 0.1.124, e um portal fora da tela aparece quando um agente o usa.
- O passo de zoom personalizado vale também para Ctrl e a roda do mouse.
- Uma mensagem longa para o Codex não fica mais parada na caixa dele como "[Pasted Content]" sem ser enviada.
- Um agente pode trocar a imagem de um card de imagem conectado a ele, um que ele abriu ou um que você colou, em vez de abrir um card novo a cada vez; fixe um card de imagem e toda imagem nova dos agentes dele entra nele.
- As fotos de um álbum têm um X para tirar uma delas.

## 0.1.148 (2026-12-08)

### Fixes

- Um /clear digitado no terminal agora limpa também o chat: o modo simples não mostra mais a conversa antiga.

## 0.1.147 (2026-12-08)

### New

- O chat de um terminal no shell oferece uma pill por agente que você tem (Claude, Codex...), com o logo, para iniciá-lo ali, e uma para continuar no PowerShell.

## 0.1.146 (2026-12-07)

### Fixes

- Shells, subagentes e monitores de um terminal saem da lista de rodando quando terminam, param ou expiram.
- O Checklist dinâmico cresce com o texto do novo item em vez de desenhá-lo por cima do cabeçalho.
- O zoom não encolhe mais os cards dinâmicos (Checklist, nota, célula de notebook, tarefas) para depois crescer de volta a cada passo.

## 0.1.145 (2026-12-07)

### New

- No modo conversa, uma sequência de ferramentas vira uma linha só, com cada ferramenta contada, e abre nas chamadas; a fonte ficou maior.
- O modo conversa avisa quando o terminal não tem agente rodando, só o shell: o que você mandar ali vira comando.
- A imagem que você manda no modo conversa aparece como imagem, não como o caminho dela; um clique abre ela grande.

### Fixes

- O Esc na barra do terminal para o agente, como na caixa dele; a barra não fica mais travada depois disso.
- A pinça no trackpad dá zoom no canvas suave, por cima dos cards também, e não trava mais em 100%.

## 0.1.144 (2026-12-04)

### Fixes

- Os links dos Ajustes e dos cards do canvas voltam a abrir no seu navegador, como o @ do GitHub nos Agradecimentos.

## 0.1.143 (2026-12-04)

### New

- Ajustes › Sobre › Agradecimentos: cada pessoa agora aparece com o avatar e o @ do GitHub, que abre o perfil.
- Kanban: arraste uma coluna pelo topo para mudar de lugar, e clique na bolinha dela para trocar a cor.

## 0.1.142 (2026-12-04)

### Fixes

- Visão de chat: a fileira de perguntas do Claude Code marca a pergunta certa, e as setas e bolinhas trocam entre elas (ficava presa no check do final).

## 0.1.141 (2026-12-04)

### New

- O terminal com responsabilidade mostra ela no topo: uma pill com o ícone e a cor da responsabilidade ao lado do nome. Clique nela para ver as instruções e editar.

### Fixes

- Instruções longas em Nova Responsabilidade (e nas outras caixas de texto dos Ajustes, das Partituras e das rotinas) não vazam mais por cima do formulário: a caixa rola.

## 0.1.140 (2026-12-03)

### New

- Fluxo de imagens: a direção criativa é opcional (uma caixa ao lado do título desliga). O agente com o prompt dele lê o tamanho e as configurações do card, gera as imagens e entrega pro card, que põe no canvas: sem mensagem indo e voltando.

## 0.1.139 (2026-12-03)

### Fixes

- Os agentes usam o card Fluxo de imagens pela conexão (o Gerar dele), em vez de clicar com o mouse.

## 0.1.138 (2026-12-03)

### New

- Clicar num subagente na aba de tarefas do terminal mostra a conversa inteira dele (o que pediram, o que ele disse, as ferramentas que usou); outro clique volta pro terminal.

### Fixes

- Mensagem de um agente pra outro não fica mais parada no campo do destino sem enviar: o Enter agora espera o destino receber o texto inteiro (mensagens longas pro Codex ficavam ali).

### Extensions

- orkestri.figcraft: os agentes abrem e exportam arquivos em qualquer pasta (antes só na pasta do card).
- orkestri.photocraft: os agentes abrem e exportam arquivos em qualquer pasta (antes só na pasta do card).

## 0.1.137 (2026-12-02)

### New

- Depois de /handoff ou /pickup a barra de mensagem lista os handoffs salvos, também no modo resumido.

## 0.1.136 (2026-12-02)

### New

- Notas e células de notebook também têm o modo dinâmico: o card cresce com o texto, o código e as saídas.

### Fixes

- A aba de tarefas do terminal mostra os subagentes que o Claude Code roda em segundo plano, e os de um agente aberto à mão num terminal comum.

## 0.1.135 (2026-12-02)

### New

- Kanban e checklist têm modo dinâmico (o card cresce e diminui com o conteúdo) e fixo (o conteúdo rola), trocado na barra de ferramentas deles.

## 0.1.134 (2026-12-02)

### Fixes

- No celular, subagentes e shells em segundo plano também aparecem embaixo da Tela, e um que está rodando pode ser parado.

## 0.1.133 (2026-12-02)

### Fixes

- No celular, a conversa não fica mais parada no que mostrava antes de o PC reiniciar.
- O celular lista os subagentes e shells em segundo plano do agente embaixo da conversa; toque em um para ver as últimas linhas.
- Importar e Abrir nos apps Craft (FigCraft e os outros) abrem nas suas pastas em vez de dar erro.
- No celular, a mensagem que você manda fica na conversa até o terminal mostrar, mesmo com o agente ainda ocupado.

## 0.1.132 (2026-12-02)

### New

- Um arquivo ao lado do botão do modo simples: cards arrastados até a caixa são guardados juntos, em descanso (os terminais param); a caixa lista o que foi guardado, e um item arrastado para o canvas volta ali, acordado.

## 0.1.131 (2026-12-02)

### New

- Um shell, subagente ou monitor clicado na aba de tarefas mostra o que ele escreveu no lugar do próprio terminal, o quanto couber; um clique em qualquer lugar fecha.
- Um portal novo já vem com o agente de usuário e o compartilhamento de login do último portal que você criou.
- Um clique no nome de um grupo abre as cores dele logo acima; um clique pinta o grupo.
- Na visualização de chat, as várias perguntas que o Claude Code faz de uma vez aparecem como bolinhas que se preenchem conforme cada uma é respondida; uma bolinha ou as setas ao lado levam até aquela pergunta.

### Fixes

- A informação do agente de usuário avisa que o portal sempre roda no motor do Edge: Firefox ou Safari mudam só como o site o enxerga.
- "Type something." numa pergunta da visualização de chat abre um campo para a sua resposta, em vez de travar e perder a pergunta.
- A visualização de chat de um terminal mostra o que você escreveu na visualização de terminal antes de trocar para ela.
- Quando o agente de um chat para com um erro ou o terminal dele termina, o chat para de mostrar que ele está trabalhando e mostra as últimas linhas que o agente deixou na tela.
- O quadro de tarefas cresce junto com as tarefas, então o fundo das colunas fica embaixo de todos os cartões, e uma tarefa levada para outra coluna desliza até lá, inclinando no caminho, como no vídeo do site.
- Um espaço com um terminal ligado a um Fichário perdia todas as ligações: os agentes não conseguiam falar entre si nem ler suas notas e portais. As ligações voltam a funcionar, e a ligação com um Fichário alcança as notas dentro dele.

## 0.1.130 (2026-12-02)

### Fixes

- Um comando com barra (como /clear) enviado pelo campo de escrita de um terminal Maestro volta a rodar, em vez de chegar ao agente como texto, e o menu `/` também lista os comandos do próprio Claude Code (clear, compact, model, resume, code-review…).

## 0.1.129 (2026-12-02)

### New

- Configurações › Sobre › Agradecimentos agora agradece a Humphry Torres, Daniel Fernandes e Marcos Gabriel.

### Fixes

- A janela de login que um portal abre ("Continuar com o Google" e parecidas) agora aparece na frente do Orkestri, em vez de abrir escondida atrás dele.

## 0.1.128 (2026-12-01)

### Fixes

- O ícone que você escolhe para o terminal de um agente volta a aparecer no lugar do logo (um terminal sem ícone escolhido continua com o logo do Claude, Codex ou Antigravity).

## 0.1.127 (2026-12-01)

### New

- O painel de tarefas ao lado do terminal tem um quadrado para parar uma tarefa e um X para tirar ela da lista.

## 0.1.126 (2026-12-01)

### New

- No painel de tarefas ao lado do terminal, clique num shell ou monitor para ver a saída ao vivo (e abrir o arquivo), ou num subagente para ler a resposta.

### Fixes

- A barra de desenho tem a seta de novo, ao lado da linha (tecla A).

## 0.1.125 (2026-12-01)

### New

- Digite / na barra de prompt rápido de um agente para escolher uma das skills dele, como o Claude Code lista (as do Codex também, escritas do jeito que o Codex usa).
- Uma cordinha pode ter a própria cor: clique nela e escolha uma embaixo dos cards.
- Uma aba na borda direita do terminal de um agente conta os subagentes, shells em segundo plano e monitores rodando; clique nela para ver a lista num painel ao lado do card.

### Fixes

- A barra de prompt rápido cresce assim que uma linha longa quebra, não só depois do Enter.
- Clicar nos pontinhos no meio do balão da cordinha corta a conexão, como a tesoura.
- Ctrl+V com um terminal selecionado cola no terminal em vez de criar uma nota (também depois do histórico do Windows+V).
- O zoom do canvas para exatamente em 100 % quando a rodinha passa por ele, e vai mais longe (5 %) e mais perto (1000 %).

## 0.1.124 (2026-12-01)

### Fixes

- Um script do agente com várias chamadas com await numa página (drawDB e outras) roda em vez de falhar.
- A barra do desenho junta as formas num botão e os lápis (lápis, lápis inteligente, pincel, marca-texto) em outro, no lugar dos 3 pontos; a mãozinha e a seta saíram.
- Modo simples: o card que um agente ou uma extensão abre (drawDB, draw.io, um app) aparece ao lado do painel em que você está, e o agente consegue usar.
- A lateral do modo simples lista os cards ligados a um terminal embaixo dele, recolhidos atrás da setinha.

## 0.1.123 (2026-12-01)

### Fixes

- Desligar o Windows ou sair da conta com o Orkestri aberto guarda as conversas: o Windows mostra "Orkestri está salvando as conversas…" enquanto ele encerra como quando você fecha.
- A lateral do modo simples lista notas, portais, checklists e os outros cards de todos os espaços, não só os agentes.
- O tamanho do texto da nota (− 14px +) muda o texto de novo, nas notas coladas também.
- A bolinha arco-íris da cor do espaço abre um seletor de qualquer cor.
- "Mover para espaço" nos cards selecionados deixa escolher um espaço que já existe ou criar um novo; não cria mais um clone toda vez.
- O Excalidraw saiu da loja; o card Esboço nativo continua.

## 0.1.122 (2026-12-01)

### Fixes

- Um espaço em descanso descansa inteiro, o canvas também: ao abrir, aparece uma tela só de descanso com Acordar espaço, em vez de cada card descansando sozinho.
- Clicar fora do card sai do modo foco de novo (a 0.1.120 tinha tirado isso por engano).
- Backspace não apaga mais o card selecionado: só a tecla Delete apaga.

## 0.1.121 (2026-12-01)

### Fixes

- O Orkestri aberto pelo Windows ao entrar, ou de novo depois de uma atualização, começava numa home vazia: sem skills, sem CLAUDE.md, sem retomar as conversas. Agora ele guarda a home do último início.

## 0.1.120 (2026-11-30)

### New

- DeckCraft, SoundCraft, AniCraft e ReaCut também acompanham o zoom do canvas, então a janela sempre cabe no card.
- Modo simples sem a fileira de abas: a lateral lista todos os cards do espaço aberto, organizados pelos grupos criados no canvas (clicar no nome do grupo recolhe); clique num card para mostrar, ou arraste para um painel.
- O app do celular continua conectado quando o celular troca de rede (5G, Wi-Fi); só pede o QR de novo se desconectar no PC ou apagar os dados.

### Fixes

- O modo foco não sai mais ao clicar fora do card (Esc duas vezes, o atalho ou dois cliques no título saem).
- No modo simples, um grupo no branco do Codex tinha o nome em branco também: agora aparece.
- O site no celular: os vídeos da parte do Git para baixo aparecem inteiros.

### Extensions

- orkestri.anicraft: acompanha o zoom do canvas (precisa do Orkestri 0.1.120).
- orkestri.deckcraft: acompanha o zoom do canvas (precisa do Orkestri 0.1.120).
- orkestri.soundcraft: acompanha o zoom do canvas (precisa do Orkestri 0.1.120).
- orkestri.reacut: acompanha o zoom do canvas (precisa do Orkestri 0.1.120).
- orkestri.print3d: Só ver, para um modelo só de olhar: sem a mesa, sem as marcas de balanço e sem as abas de impressão.

## 0.1.119 (2026-11-30)

### New

- As abas do fichário mostram o nome de cada nota.
- Segurar uma nota em cima de outra por um instante junta as duas num fichário.

## 0.1.118 (2026-11-30)

### New

- Descansar um espaço de trabalho inteiro (no menu dele na barra lateral): terminais, páginas e apps param e quase não gastam memória; uma lua marca o espaço na barra, e Acordar traz de volta.
- O tamanho da fonte da nota sobe e desce de um em um (− e +) no lugar da fileira de tamanhos fixos.

### Extensions

- orkestri.print3d: sem a coluna do agente no card (o agente é o terminal ligado); toda configuração do OrcaSlicer pode ser mudada pelo agente.

## 0.1.117 (2026-11-30)

### New

- FigCraft, PhotoCraft, FilmCraft, VectorCraft e GridCraft acompanham o zoom do canvas como o WordCraft, então a janela sempre cabe no card (pacotes Craft 1.2.5).
- Lápis: cor, espessura, traço, preenchimento, cantos e tamanho do texto ficam numa barra fina à esquerda do canvas, como no Excalidraw; o ⋮ no fim da barra tem pincel, desenho inteligente, marca-texto e as outras formas. Cantos em 0 deixam a forma com canto reto.

## 0.1.116 (2026-11-30)

### New

- O lápis agora funciona como o Excalidraw: a barra dele (cadeado, mão, selecionar, retângulo, losango, elipse, seta, linha, desenhar, texto, borracha) com os atalhos, formas à mão com cantos arredondados, volta para selecionar depois de cada forma (a não ser com o cadeado); caneta, pincel, desenho inteligente e setas presas aos cards continuam. O botão separado do Esboço saiu da barra.

### Fixes

- O Claude Code no WSL volta depois de reiniciar também quando a distro usa o Claude do Windows.
- Programas de terminal que usam o mouse (htop, lazygit, menus) recebem seus cliques; arrastar continua selecionando texto para copiar, e Shift+clique fica com o terminal.

### Extensions

- orkestri.wordcraft: a janela acompanha o zoom do canvas, então sempre cabe no card (pacotes Craft 1.2.4).

## 0.1.115 (2026-11-30)

### New

- Vários cards selecionados: "Mover para novo espaço" no menu deles leva os cards, com as ligações entre eles, para um espaço novo e abre ele.
- O menu @ do terminal lista os apps instalados ("Usar WordCraft" abre ele ao lado do terminal, ligado). Seções longas viram uma linha só até você digitar.
- O Design é o FigCraft da Loja: instalado, ele aparece como Design na barra e em Adicionar. O card de Design antigo saiu.

### Fixes

- Os apps das extensões não acumulam mais no disco: depois de atualizar um app, o download e as versões antigas dele são apagados (antes ficava tudo guardado, gigas depois de algumas atualizações).

### Extensions

- orkestri.wordcraft: os agentes voltam a usar ele (os comandos eram recusados), e "só o resultado" mostra só a página (pacotes Craft 1.2.3).

## 0.1.114 (2026-11-30)

### New

- Esboço: um quadro no estilo do Excalidraw desenhado pelo próprio Orkestri (sem página web). Retângulo, elipse, losango, seta, linha, mão livre, texto, cores e preenchimento, mover, redimensionar, desfazer, importar e exportar `.excalidraw`; os agentes desenham nele com `orkestri card write`.
- Loja: "Atualizar todas" atualiza todas as extensões e temas de uma vez, sem perguntar; Desinstalar agora pergunta antes.

## 0.1.113 (2026-11-30)

### Fixes

- Terminal do WSL com a pasta do espaço de trabalho (".") volta a abrir: ficava preto no PC e vazio no celular.

## 0.1.112 (2026-11-29)

### New

- Wire: "Abrir com o computador" em Configurações › Wire abre o Orkestri quando você entra no computador, e o app do celular acha o PC fora de casa depois de reiniciar (o PC publica o endereço novo, lacrado com o seu código de acesso).

## 0.1.111 (2026-11-29)

### New

- Impressão 3D: o card tem um chat com o agente do terminal ligado, uma aba Fatiar (camada, preenchimento, paredes, suporte, filamento) que fatia com o motor do OrcaSlicer sem abrir a janela dele, e um botão Imprimir para a K1C.

### Fixes

- Um terminal que um agente abre num espaço do WSL com pasta Linux (`/home/...`) começa nela; a pasta virava um caminho do Windows quebrado e o terminal ficava preto.

### Extensions

- orkestri.print3d: 1.3.0 com o chat, a aba Fatiar e o botão Imprimir.

## 0.1.110 (2026-11-29)

### New

- Calendário: a caixa de novo evento mostra os calendários como tags para escolher, e um evento aberto troca de calendário pela tag.

### Fixes

- A caixa de novo evento do calendário fecha quando você clica fora dela.
- Um agente com responsabilidade (Claude Code) começa na pasta do projeto, não em `.orkestri/roles/...`; as instruções da responsabilidade continuam chegando nele.
- O Claude Code num terminal do WSL volta para a conversa quando o Orkestri abre de novo.
- Um terminal que roda no WSL não oferece mais os shells do Windows: ele diz que usa o shell padrão da distro.

### Extensions

- orkestri.lucid-volcano: Lucid Volcano com as cores atualizadas pelo autor (os dois temas azul-marinho, seleção rosa).

## 0.1.109 (2026-11-29)

### New

- O olho de "só o resultado" fica no cabeçalho do card do app. Apps que um agente abre já começam mostrando só o resultado; você troca no card, e os agentes também podem trocar.
- Os cards do Excalidraw, Impressão 3D e drawDB têm cara de Orkestri: ícone e nome do app, sem barra de endereço nem ferramentas de página.
- Com o medidor de tokens ligado, clicar numa conexão mostra quantas chamadas passaram por ela e os tokens e o custo gastos.

### Extensions

- orkestri.reacut: visão só do resultado (só o player do vídeo; "aguardando um projeto" até ter clipes).
- orkestri.print3d: cada versão que o agente salva vira um passo que dá para clicar e rever.
- orkestri.figcraft: o agente abre o documento antes e começa na visão só do resultado.
- orkestri.photocraft: o agente abre o documento antes e começa na visão só do resultado.
- orkestri.filmcraft: o agente abre o projeto antes e começa na visão só do resultado.
- orkestri.vectorcraft: o agente abre o documento antes e começa na visão só do resultado.
- orkestri.gridcraft: o agente abre a planilha antes e começa na visão só do resultado.
- orkestri.wordcraft: o agente abre o documento antes e começa na visão só do resultado.
- orkestri.deckcraft: o agente abre a apresentação antes e começa na visão só do resultado.

## 0.1.108 (2026-11-29)

### New

- Apps num card podem mostrar só o resultado: o olho na barra do card esconde as ferramentas (o monitor do vídeo, a apresentação, o desenho), a chave inglesa traz de volta.

### Extensions

- orkestri.figcraft: visão só do resultado (a interface sem os painéis do editor).
- orkestri.photocraft: visão só do resultado (a imagem em tela cheia).
- orkestri.filmcraft: visão só do resultado (o monitor do vídeo).
- orkestri.vectorcraft: visão só do resultado (a arte).
- orkestri.gridcraft: visão só do resultado (a planilha sem faixa de opções e barra de fórmulas).
- orkestri.wordcraft: visão só do resultado (modo de leitura).
- orkestri.deckcraft: visão só do resultado (a apresentação).

## 0.1.107 (2026-11-29)

### New

- Ctrl+P no canvas: busque tudo o que dá para adicionar (cards, terminais, apps das extensões) pelo nome e aperte Enter para criar.
- Com mais de cinco apps de extensões, o Adicionar junta todos num submenu Extensões.
- Os blocos do n8n ganharam cara: ícone e cor por nó, uma linha dizendo o que ele faz e animação enquanto roda, dá certo ou falha; os campos aparecem com o bloco selecionado.

### Fixes

- Programas que desenham a própria barra de título (OrcaSlicer) agora abrem dentro do card, e não soltos na tela.

### Extensions

- orkestri.uptime: o card Uptime agora é uma extensão (instale na Loja para continuar usando).
- orkestri.print3d: OrcaSlicer num card ao lado do visualizador, o instalado no computador ou baixado com a extensão.
- orkestri.reacut: ReaCut com as cores do Orkestri.

## 0.1.106 (2026-11-29)

### New

- O Design agora é o FigCraft: a ferramenta Design abre o FigCraft num card (design de interface e protótipos, abre arquivos .fig, Penpot e Sketch); na primeira vez o Orkestri baixa sozinho, e ele não aparece mais na Loja.

## 0.1.105 (2026-11-29)

### New

- Apps de página leem a pasta do espaço: os arquivos que um agente grava lá (um modelo 3D, um G-code) aparecem no card conforme mudam.

### Extensions

- orkestri.print3d: Impressão 3D, o modelo que um agente ligado grava aparece ao vivo com os balanços em vermelho, tamanho e se cabe, o G-code camada por camada e a impressora Klipper (Creality K1C) com a câmera.
- orkestri.drawdb: drawDB, diagramas de banco de dados num card; agentes ligados importam SQL e criam tabelas e relações enquanto você vê, e exportam o SQL.

## 0.1.104 (2026-11-29)

### New

- Card Uptime (Adicionar › Uptime): cole o endereço da página de status de um Uptime Kuma e veja cada monitor no ar ou caído, o uptime de 24 h, o ping e os últimos batimentos, lidos de fora a cada minuto; um monitor que cai é avisado, e agentes ligados leem o card.

## 0.1.103 (2026-11-29)

### Fixes

- Apps Craft: sem aviso de atualização próprio (quem atualiza é a Loja); PhotoCraft e FigCraft gravam e tiram foto na pasta do espaço; `orkestri app` religa o app do card depois que o Orkestri reinicia.

### Extensions

- orkestri.figcraft: FigCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.photocraft: PhotoCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.anicraft: AniCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.filmcraft: FilmCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.vectorcraft: VectorCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.gridcraft: GridCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.wordcraft: WordCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.deckcraft: DeckCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.
- orkestri.soundcraft: SoundCraft 1.1.0, sem aviso de atualização próprio, arquivos na pasta do espaço.

## 0.1.102 (2026-11-29)

### New

- Apps de página na Loja: uma ferramenta web que vem dentro da extensão abre num card como parte do Orkestri, sem barra de endereço, sem servidor e sem navegador; agentes abrem ao lado deles com `orkestri app` e trabalham nela.
- `orkestri portal` aceita `--file` para um argumento longo (um script para `eval`).

### Fixes

- Uma página web do computador (um .html colado) volta a abrir no portal em vez de "somente http:// ou https://".

### Extensions

- orkestri.excalidraw: Excalidraw, o quadro desenhado à mão, num card; agentes desenham formas, textos e setas nele enquanto você vê.

## 0.1.101 (2026-11-29)

### New

- Medidor de tokens: com a extensão ligada, cada terminal de agente ganha uma pílula com os tokens da conversa, o custo e o contexto em uso (Claude Code e Codex).

### Extensions

- orkestri.token-meter: Medidor de tokens, a pílula de tokens, custo e contexto em cima de cada terminal de agente.

## 0.1.100 (2026-11-29)

### New

- Agentes trabalham nos seus apps na sua frente: com uma extensão de app instalada, o terminal abre o app ao lado dele (`orkestri app`) e faz o trabalho ali passo a passo, cada mudança aparecendo na hora, dentro do Orkestri como janela própria.
- Onde nascem os terminais novos do Maestro (Configurações › Terminais): perto em espaço livre, um em cima do outro, ou seguindo um formato (linha, coluna, grade, círculo).

### Extensions

- orkestri.figcraft: FigCraft, design de interface e protótipos, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.photocraft: PhotoCraft, edição de fotos, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.anicraft: AniCraft, animação 2D, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.filmcraft: FilmCraft, edição de vídeo, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.vectorcraft: VectorCraft, arte vetorial, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.gridcraft: GridCraft, planilhas, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.wordcraft: WordCraft, documentos (docx), da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.deckcraft: DeckCraft, apresentações (pptx), da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.
- orkestri.soundcraft: SoundCraft, áudio e música, da ArtCraft, como janela própria num card; agentes abrem e usam enquanto você vê.

## 0.1.99 (2026-11-29)

### New

- Calendário: visões Dia, Semana, Mês e Ano, os calendários (Casa, Trabalho, Família, Pessoal) para mostrar ou esconder, um mês pequeno à esquerda e busca com os resultados à direita. Eventos podem ter hora de fim, vários dias e local; agentes ligados leem e escrevem tudo isso e podem abrir uma visão e um dia para você.

### Fixes

- Modo resumido: imagens coladas na mensagem agora vão junto com o texto em vez de ficarem no campo.

## 0.1.98 (2026-11-28)

### Fixes

- Música: entrar com Google percebe sozinho quando você já está logado nos portais; não precisa mais apertar Pronto.
- Modo resumido: mensagens não somem mais quando o agente compacta ou retoma a conversa.
- Modo resumido (PC e celular): rolando para cima, o chat não pula mais para o fim; aparece "Nova resposta ↓" para descer.
- Terminais Maestro ganham a coroa no cabeçalho e na lista do espaço.

## 0.1.97 (2026-11-28)

### New

- Música: o card ganhou um + para adicionar provedores, cada um explicando o que faz e o que não faz. YouTube Music agora toca aqui mesmo no Orkestri, sem nada aberto (busca, próxima, voltar, arrastar na barra; entre com Google para ver suas playlists). Mídia do PC mostra e controla o que toca em qualquer app do PC, com a capa. O Spotify continua.
- A pílula de música mostra a capa do que toca, venha de onde vier.

### Extensions

- orkestri.music: 1.2.0, provedores YouTube Music (toca aqui), Spotify e Mídia do PC.

## 0.1.96 (2026-11-28)

### Fixes

- Modo resumido do terminal: o texto pode ser selecionado e copiado, e um link clicado abre um portal ao lado do terminal, já conectado a ele.

## 0.1.95 (2026-11-28)

### New

- Lista do contador do espaço de trabalho: o que está conectado a um terminal fica embaixo dele, aberto e fechado pela seta à direita; a linha ainda leva ao card, e a nota aparece com o ícone na cor dela.
- Celular: Ajustes › Tema, igual ao PC ou um tema próprio do aparelho.

### Fixes

- Música: as playlists e a busca do Spotify aparecem em segundos (antes as capas baixavam uma por vez), a busca roda ao parar de digitar e uma listagem que falhou tenta de novo.

### Extensions

- orkestri.neon-sunset: 1.0.0, tema Neon Sunset na paleta do GTA VI com fundo animado no canvas (sai junto ao desinstalar).

## 0.1.94 (2026-11-27)

### New

- Celular: um portal abre mostrando a página como está no PC, atualizada a cada poucos segundos, com recarregar no PC.
- Canvas do celular: os terminais mostram a conversa simplificada e rolam quando escolhidos.
- Canvas do celular: os desenhos aparecem, e o lápis desenha no canvas (cores, desfazer).

## 0.1.93 (2026-11-27)

### New

- Card Música (Adicionar › Música): Spotify com a sua conta (o que toca, botões, busca, suas playlists, em qual aparelho toca; Premium) ou YouTube Music (busca e toca pelo card). A pílula do canto abre o player inteiro, também no modo UI, e um terminal ligado controla a música.

### Extensions

- orkestri.music: 1.1.0, o card Música.

## 0.1.92 (2026-11-27)

### New

- Canvas do celular: o card escolhido muda de tamanho puxando as bordas e os cantos (alças nele); dois dedos voltam a dar zoom no canvas.
- Ícones maiores no card de terminal.

### Fixes

- Wire: "Desconectar" um aparelho nas Configurações agora vale na hora (gera um código novo, e o app do celular não se pareia de novo sozinho).
- O mascote não cobre mais a pílula da Música no canto.

## 0.1.91 (2026-11-27)

### New

- Linux: os portais mostram as páginas dentro do Orkestri (WebKitGTK), com os logins guardados, e também os players de música e os comandos de portal dos agentes. O AppImage precisa do WebKitGTK 4.1 do sistema e diz como instalar quando falta.

## 0.1.90 (2026-11-27)

### New

- Música pela Loja: a extensão Música acrescenta Adicionar › Música › Spotify ou YouTube Music, um player com o seu login que continua tocando em segundo plano, uma pílula no canto do canvas com a música e voltar, tocar/pausar e próxima, e agentes de terminais ligados podem tocar, pausar, pular ou dizer o que está tocando.
- Colar um endereço web no canvas abre um portal nele.

## 0.1.89 (2026-11-27)

### Fixes

- Portais brancos em todas as páginas, mesmo reiniciando: um Orkestri anterior tinha deixado o navegador dele rodando (que parou de desenhar), e os portais do Orkestri novo se juntavam a ele. Agora o Orkestri encerra esse navegador que sobrou antes de abrir os portais.

## 0.1.88 (2026-11-27)

### New

- Uma página web (.html) colada ou anexada no canvas abre num portal, lida da pasta dela neste computador (servida só para aquele portal, com um nome próprio).

### Fixes

- Linux: o portal não mostra mais uma página branca: avisa que a página abre no navegador, com um botão que abre lá.

## 0.1.87 (2026-11-27)

### New

- Wire: até 2 aparelhos, cada um com a sua chave. Configurações › Wire lista os aparelhos, cada um com Desconectar; um terceiro é avisado para liberar lugar. O código de acesso só conecta aparelhos novos (um código novo não derruba mais os que já estão), e códigos errados agora bloqueiam só o endereço que os mandou. As notificações do app Android usam a chave do aparelho: instale o app desta versão.
- Canvas do celular: dois dedos no card escolhido mudam o tamanho dele; um dedo no corpo (as linhas de um terminal) move o canvas, a janela fica onde está, e a linha do título é que move a janela.

## 0.1.86 (2026-11-27)

### New

- Terminais novos começam na cor do agente: Claude Code laranja, Codex branco, Antigravity azul (um modelo com cor própria mantém a dele).

### Fixes

- A roda de cor das cores do terminal abre um seletor de qualquer cor; antes não fazia nada, só as cores prontas funcionavam.

## 0.1.85 (2026-11-27)

### New

- App do celular: os grupos de terminais são os grupos do canvas (Agrupar no PC). Um grupo criado, renomeado ou esvaziado no celular muda no PC também, e o que o PC agrupa aparece no celular. Os grupos antigos, que existiam só no celular, não foram trazidos.

### Fixes

- A banda voltou a poder ser arrastada, pela linha de cima (o nome e a faixa do terminal).

## 0.1.84 (2026-11-27)

### New

- Whisper no ditado: Configurações › Geral › Voz › Modelo do ditado › Whisper Turbo (baixa uma vez, cerca de 560 MB) entende melhor português com termos em inglês (deploy, branch, commit, merge) que o Parakeet, no PC e pelo celular. Ditados longos são ouvidos em pedaços de até 28 s, cortados onde você pausa. O ditado do celular também usa a sua lista de palavras em inglês.

## 0.1.83 (2026-11-27)

### Fixes

- App do celular e Linux: os agentes mostram os mesmos logos do Windows em todo lugar (o mascote em pixel do Claude Code, Codex, Antigravity), inclusive os modelos de um novo terminal no celular, lidos do mesmo jeito que o desktop lê.

## 0.1.82 (2026-11-27)

### New

- Handy no Linux também: a extensão Handy da Loja (1.1.0) baixa a versão Linux do Handy para a pasta do próprio Orkestri, então o ditado pelo Handy funciona nos dois sistemas sem precisar instalar o Handy antes.

## 0.1.81 (2026-11-27)

### New

- Handy pela Loja: a extensão Handy baixa o Handy para a pasta do próprio Orkestri (nada é instalado no computador) e o acrescenta em Configurações › Geral › Voz › Ditado; sem ela, essa linha leva à Loja.

## 0.1.80 (2026-11-27)

### New

- Ditado pelo Handy: Configurações › Geral › Voz › Ditado pode passar o microfone para o app Handy (handy.computer, grátis), que grava com Whisper ou Parakeet e cola o texto no campo do terminal.
- Palavras em inglês no ditado em português: Configurações › Geral › Voz › Palavras em inglês abre uma lista (deploy, commit, ou `comite = commit`); uma palavra ouvida quase igual vira a da lista.

### Fixes

- Apertar o alto-falante de novo para a leitura da resposta na hora, em vez de no fim.
- Linux: a opção "fechar para a bandeja" saiu (ainda não há bandeja), e as bordas da janela não redimensionam mais em tela cheia.

## 0.1.79 (2026-11-27)

### New

- O modo chat mostra as ferramentas do agente como no celular: cada uma (`Bash(cargo test)`) abre no que ela imprimiu, e uma sequência da mesma ferramenta vira uma linha só ("Bash ×3") que abre nas chamadas.
- O Claude Code aparece com o mascote em pixel no lugar do asterisco, e o menu Terminais (canvas e modo simples) e o Início Rápido do novo terminal mostram o logo de cada agente.

### Fixes

- Modo simples: uma mensagem longa colada não aparece mais duas vezes (a segunda dentro de tags `<pasted_content>`).

## 0.1.78 (2026-11-27)

### New

- Orkestri para Linux: um AppImage (`Orkestri-x86_64.AppImage` na página da versão), um arquivo só para baixar, marcar como executável e abrir, com atualizações assinadas como no Windows. Canvas, terminais, agentes, notas, o comando `orkestri`, Wire, ditado e respostas faladas funcionam; os portais web abrem no navegador do sistema por enquanto. O que ele precisa do sistema está em docs/linux.md.

## 0.1.77 (2026-11-27)

### Fixes

- App Android: o canvas podia travar depois de muito zoom para perto ou para longe, até apertar um botão de zoom. Os dedos que o canvas acompanha agora sempre batem com os que o celular informa, a vibração do limite do zoom não interrompe mais a pinça, e o zoom próprio do WebView do app foi desligado. Se ainda travar, apertar um botão de zoom manda os últimos toques para o PC (wire/diag.log), para achar a causa.

## 0.1.76 (2026-11-27)

### New

- Wire: fotos, arquivos e gravações enviados do celular são limpos sozinhos: tudo com mais de 7 dias, e os mais antigos quando a pasta passa de 300 MB.

### Fixes

- Canvas do celular: arrastar e fazer pinça funcionam nos celulares em que o WebView tomava esses gestos para si (o canvas não mexia nem dava zoom, mas o toque funcionava): o canvas agora lê os dedos como toques e não deixa o navegador pegá-los.

## 0.1.75 (2026-11-27)

### New

- Canvas do celular: as conexões penduram como corda, com a mesma física do PC, balançando quando um card se mexe e parando quando assentam; em Ajustes › "Conexões como corda" elas voltam a ser retas.
- Tablet: a barra de cima fica alinhada com a coluna centralizada embaixo dela.

## 0.1.74 (2026-11-27)

### New

- App Android: os toques vibram com os efeitos do próprio celular, conforme a ação: conectar dois cards, trocar de aba, soltar um card, apagar, enviar, gravar, áudio entendido, limite do zoom.
- Celular: a opção "Type something." de uma pergunta abre o campo para você escrever; ao enviar, a pergunta é respondida com o seu texto.
- App Android: avisos mais claros e só quando importam: "Claude Code pergunta" com o workspace, a pergunta e as opções como botões; "terminou" só para agente que trabalhou 20 s ou mais, com a última coisa que disse e quanto tempo levou. Somem quando você abre o app ou o terminal volta a trabalhar.

### Fixes

- Canvas do celular: com muito zoom, arrastar em cima do texto de uma nota ou checklist volta a mover o canvas (o celular tratava como rolagem do texto).
- Celular: a conversa do Codex mostra cada linha separada (linhas que ele completa com espaços até a borda vinham coladas), uma citação na resposta não vira mensagem sua e o rodapé sai; a caixa de digitação do Claude Code não aparece mais como mensagem "─────❯".

## 0.1.73 (2026-11-27)

### New

- App Android: o ícone é o do Orkestri. A primeira tela tem o estilo da página do celular: "Ler QR code" sobe um card com a câmera num quadrado arredondado, a moldura onde o QR encaixa e uma linha passando; ou cole o link do QR, ou digite só o código de acesso (o app acha o PC na rede de casa). Em Configurações › Wire o PC copia o link do QR.
- Claude Code, Codex e Antigravity aparecem com os logos de verdade, na cor do terminal: no card, no `@`, nas ligações e no celular.
- Lead: o `@` abre uma árvore, no PC e no celular: cada workspace, os terminais dele e, abrindo com → (← fecha), o que está ligado a cada terminal; uma nota escolhida ali vai para o Lead com o texto dela. O texto de explicação fecha de vez no ×, e a lista de terminais de cima começa recolhida.

### Fixes

- Lead: o menu do `@` aparecia por baixo do texto do painel.

## 0.1.72 (2026-11-27)

### New

- Orkestri Wire para Android: um app de verdade (OrkestriWire.apk, na página da versão e em Ajustes da página do celular). Leia o QR de Configurações › Wire com a câmera uma vez; em casa ele usa a rede de casa e fora usa o túnel, e acha sozinho o endereço novo do túnel quando o Orkestri reinicia.
- App Android: avisa com o app fechado quando um agente pergunta (as opções da pergunta viram botões na notificação, respondidos no PC) ou termina; grava o microfone também em casa; vibra; o botão voltar volta dentro do app.

## 0.1.71 (2026-11-27)

### New

- App do celular: crie um terminal como Claude Code, Codex ou shell (os presets do diálogo do PC); cada terminal mostra o ícone do seu agente.
- App do celular: anexe uma foto (tirada na hora ou da galeria) ou qualquer arquivo à mensagem, e grave áudio que o ditado do próprio PC transforma em texto; `@` menciona o que está ligado ao terminal, como no PC.
- App do celular: grupos de terminais em Terminais (segure um terminal para pôr num grupo), guardados no PC; o canvas não muda.
- App do celular: toque numa linha do canvas para desconectar; os workspaces também trocam pelo canvas; a marca da barra de abas escorre de uma aba para a outra como uma gota de líquido.
- App do celular: a mesma ferramenta rodada várias vezes seguidas (Bash ×4) vira uma linha só na conversa; abra para ver cada chamada, e cada chamada para ver a saída.

### Fixes

- App do celular: checklist e nota no canvas mostram o texto inteiro, rolando com o dedo quando o card está escolhido.
- App do celular: com muito zoom, arrastar sobre um card move o canvas (só o card escolhido se move); um canvas grande não trava mais o PC a cada atualização.
- App do celular: a sugestão do Claude Code na caixa de texto dele, o aviso "Press up to edit queued messages" e as linhas "Worked for" do Codex não aparecem mais como mensagens.

## 0.1.70 (2026-11-27)

### New

- O app do celular (Wire) é novo: o canvas desenhado no próprio celular, então mover, criar e conectar cards responde na hora e chega no PC logo depois; dá pra criar todo tipo de card por lá; notas e checklists abrem e editam, também pelos itens ligados a um terminal; pinça para zoom, transições suaves e vibração. Ele vem do próprio Orkestri, então está sempre na mesma versão do app.
- Docker e SSH viraram cards que o Orkestri desenha (com as extensões da loja, 2.0.0): o Docker lista seus contêineres por projeto com estado, portas, CPU e memória, inicia, para, reinicia e mostra os logs no card; o SSH conecta em qualquer computador pelo endereço (ou um host do seu config do SSH), mostra o estado dele e abre um terminal já logado. Os terminais ligados usam os dois.

## 0.1.69 (2026-11-26)

### Fixes

- O Lead agora é uma conversa: ele mesmo te responde e não manda nada para os terminais por conta própria. Marcar um terminal com @ só faz ele olhar aquele terminal de perto; ele só envia uma mensagem quando você pede ("envie para o Codex: rode os testes") e diz para quem enviou.
- O Wire não tem mais a chave "acesso de fora de casa": com o Wire ligado, o QR code funciona em casa e fora.

## 0.1.68 (2026-11-26)

### Fixes

- O terminal no modo chat agora mostra o que o agente está perguntando: as perguntas de permissão, menus e listas de escolha do Claude Code e do Codex aparecem no pé do chat como botões, e um toque responde. O celular (Wire) mostra os mesmos botões.

## 0.1.67 (2026-11-26)

### Fixes

- Os portais apareciam pretos em algumas placas Intel (como a UHD 630) com a aceleração de hardware ligada: nelas as páginas agora são desenhadas de outro jeito, e o app continua acelerado.

## 0.1.66 (2026-11-26)

### New

- Conexões com pontas fixas: arraste qualquer ponta de uma conexão pela borda do card para deixá-la exatamente onde quiser; ela encaixa nos cantos, nos meios e nos quartos de cada lado. O modo circuito também segue esses pontos.

## 0.1.65 (2026-11-26)

### New

- Janela de app: a janela presa num card pode ser silenciada, posta em descanso (escondida e sem som; um clique no card traz de volta) ou trocada por outra janela aberta, pela barra do card.

## 0.1.64 (2026-11-26)

### New

- Lead: vê todos os terminais de todos os espaços de trabalho (Maestros com coroa) e fala só com quem você marca: um terminal com @Nome, todos os Maestros com @allMaestro, todos os terminais com @all. Sem marcar ninguém, quem responde é a IA do próprio Lead, que conhece os terminais e a tela dos Maestros.
- Lead: painel maior, grupos começam recolhidos; um clique num terminal mostra a tela dele ali mesmo (sem IA, sem gastar token), a seta vai até ele.
- Configurações › Geral › Lead: o mascote (ligado ou não) e a animação dele (parado, ou pulando enquanto um Maestro trabalha). O Lead inteiro pode ser desligado em Módulos.
- Clicar na notificação de um terminal abre o Orkestri nele, pronto para digitar.
- A visão dos andares mostra sempre o canvas inteiro, seja qual for o zoom; ao fechar, a câmera volta onde estava.

### Fixes

- WSL: as conversas dos agentes que rodam no WSL voltam a ser retomadas quando o Orkestri reabre.
- Checklist: a caixa "Adicionar um objetivo" e um item em edição crescem com o texto.
- O botão que abre um popover de um card (páginas do fichário, caixa de edição de um grupo, cores) fecha ao ser apertado de novo.
- Uma faxina grande: cerca de 2.100 linhas de código que nada usava mais saíram.

## 0.1.63 (2026-11-26)

### New

- O mascote do Lead é opcional (Configurações › Geral › Aparência): desligado, o Lead vira um botão simples com uma coroa, sem animação.

### Fixes

- Terminais mais rápidos: telas cheias de linhas e molduras (as do Claude Code) desenham em cerca de 40% menos tempo.
- Os segredos (Google, bots, Figma) não são mais abertos a cada quadro enquanto um calendário ou as Configurações aparecem.
- Quadros lentos citam partes mais finas no log (seções das Configurações, o calendário), para achar a próxima lentidão.

## 0.1.62 (2026-11-26)

### New

- Wire: um QR code só para casa e fora (ligar o Wire liga também o acesso de fora).
- Wire: um terminal no celular aparece como conversa: o que o agente fala em balões, o que você pediu à direita, "pensando…" enquanto ele trabalha, e os comandos, códigos e saídas recolhidos até você tocar. "Tela" mostra a tela crua.

## 0.1.61 (2026-11-26)

### New

- Wire: aponte a câmera do celular para um QR code em Configurações › Wire e pronto. No Wi-Fi de casa conecta direto; ligue "Acesso de fora de casa" para um segundo QR code que funciona de qualquer lugar (um endereço seguro da Cloudflare, sem conta, enquanto o Orkestri estiver aberto). A página do celular mostra como está conectada e a velocidade, e pode ser adicionada à tela inicial como app.

### Fixes

- O Wire com a porta ocupada (outro Orkestri aberto com o Wire ligado) avisa nas Configurações em vez de tentar de novo a cada quadro.

## 0.1.60 (2026-11-26)

### New

- Orkestri Wire: o Orkestri no celular, em casa ou fora, pela sua rede Tailscale ou NetBird. Ligue em Configurações › Wire, abra no celular o endereço que aparece ali e digite o código de acesso uma vez: os terminais (ler e escrever em cada um), o Lead (marcar Maestros, ver a resposta junta) e o canvas (uma imagem ao vivo: um toque clica ali, o texto vai para o que estiver com o teclado).

## 0.1.59 (2026-11-26)

### New

- Lead: os Maestros agrupados por espaço de trabalho, cada grupo recolhe com um clique no nome. O @ de um Maestro marca e, clicado de novo, desmarca; @todos acende todos.

## 0.1.58 (2026-11-26)

### New

- Lead: os Maestros ficam um por linha, descendo no painel (rola depois de cinco), em vez de pills crescendo para o lado.
- IA do Lead: todas as IAs conhecidas aparecem (as não instaladas em cinza), um comando seu (Personalizado…, a entrada vai no stdin) e qualquer modelo digitado à mão (Personalizado… no menu de modelo).

## 0.1.57 (2026-11-26)

### New

- Janela de app: qualquer programa já aberto pode morar num card. Código › Janela de app, escolha a janela: ela sai de onde estava e da barra de tarefas e aparece no card; "Soltar janela" ou fechar o card (ou o Orkestri) devolve ela como era.

## 0.1.56 (2026-11-26)

### New

- O Lead tem IA própria: quando os Maestros com quem você falou respondem, ela junta as respostas numa só. Escolha a IA (Claude Code, Codex, Antigravity, OpenCode ou Gemini CLI, as que estiverem instaladas), o modelo e o esforço no topo do painel do Lead.

## 0.1.55 (2026-11-26)

### New

- Lead: marque quem ouve com @. Digite @ para ver a lista, ou use o @ na pill de cada Maestro; @todos no topo manda para todos.

## 0.1.54 (2026-11-26)

### Fixes

- Clicar na barra de endereço de um portal não congela mais o app inteiro.

## 0.1.53 (2026-11-26)

### New

- O Lead vê os Maestros de todos os espaços de trabalho. Cada um é uma pill: clique para ir até o terminal, passe o mouse para ver as últimas linhas da tela.

## 0.1.52 (2026-11-26)

### New

- O Lead virou um pet: o rostinho do Orkestri no canto do canvas pula quando um Maestro trabalha e mostra quantos esperam você.

### Fixes

- Quadros lentos ficam registrados no log com a parte que demorou, para achar a lentidão ao digitar.

## 0.1.51 (2026-11-25)

### New

- Celular em descanso: depois de 10 minutos sem mudança na tela nem toque, o emulador desliga guardando o estado e o card mostra a última imagem; um clique acorda em segundos.

## 0.1.50 (2026-11-25)

### New

- Modo Lead: a coroa no canto do canvas abre um chat com todos os Maestros do espaço de trabalho de uma vez, sem conectar.
- Status dos terminais mais claro: trabalhando, aguardando você, sem interação ainda, parado ou desligado.
- Configurações > Geral > Notificações: liga e desliga as notificações do Windows.

### Fixes

- O app não trava mais ao clicar num campo enquanto uma página pesada (como o ClickUp) está com o teclado.
- Clicar fora do card no modo foco sai do modo foco.

## 0.1.49 (2026-11-25)

### Fixes

- Terminais trazidos do Maestri (inclusive em WSL) podem recrutar: o orkestri recruit não os toma mais por remotos por causa de configurações vazias.

## 0.1.48 (2026-11-25)

### New

- Álbum: as imagens que um terminal gera em sequência (Codex, Gemini) ficam juntas num card de álbum em grade; um clique abre a imagem grande, com setas para as outras e Ctrl+C para copiar.
- Configurações > Geral > Ponta da conexão: automática, ou fixa no ponto da borda de onde a conexão saiu e onde foi solta.

## 0.1.47 (2026-11-25)

### Fixes

- Um Maestro em WSL cria novos terminais pelo orkestri recruit, na mesma distro, em vez de tentar abri-los mexendo no computador.
- O agente de um terminal Maestro é avisado de que é o Maestro nas mensagens da barra.

## 0.1.46 (2026-11-25)

### New

- Ctrl+C numa imagem selecionada no canvas copia a imagem para a área de transferência.
- Imagens e arquivos no canvas se ligam a um terminal pelo ponto da borda ou pela barra; o agente lê o arquivo.

## 0.1.45 (2026-11-25)

### New

- Checklist com anexos: cole (Ctrl+V) ou arraste imagens e arquivos; eles ficam no texto onde foram colados, como na barra de mensagem. Clique abre, botão direito tira.
- Colar um texto de várias linhas no checklist cria um item por linha.
- Configurações > Geral > Aparência: fonte do app inteiro e tamanho (90% a 175%).
- O contador de terminais de um espaço de trabalho abre a lista dos cards dele, com o status de cada terminal; um clique leva o canvas até o card.
- Segure Espaço e arraste para mover o canvas.
- Modo foco deixa a barra de cima visível, com margem e animação; um botão leva à tela toda.
- Calendário: tamanho do texto ajustável na barra do card.

### Fixes

- O login do Google no calendário fica salvo no perfil e vale para qualquer card de calendário.
- Terminais WSL trazidos do Maestri agora recebem o comando orkestri e as skills do Orkestri dentro do WSL.
- A caixinha do checklist acompanha textos grandes.

## 0.1.44 (2026-11-25)

### New

- "Entrar na reunião" de um evento do calendário abre a reunião num portal ao lado do calendário.

### Fixes

- O emulador de celular no card ficou liso: a tela e os toques vão direto pelo emulador (como no Android Studio), e arrastar rola ao vivo.
- O app não fecha mais ao selecionar texto do terminal a partir da borda direita de uma linha.

## 0.1.43 (2026-11-25)

### New

- Os agentes podem criar um card de checklist, tarefas, calendário ou cliente de API ligado a eles e renomear cards (`card create`, `card rename`).
- Os agentes podem colocar arquivos do computador num campo de arquivo de uma página (`portal upload`).

### Fixes

- O emulador de celular iniciado pelo card roda na GPU do computador (antes desenhava na CPU, lento e pesado), e a tela e os toques ficaram mais rápidos. Reinicie um emulador que já estava aberto.

## 0.1.42 (2026-11-25)

### New

- O tamanho do texto fica sempre na barra, "− 14px +": clique nos botões, arraste o número para os lados ou clique nele e digite. No checklist, notas, textos, notebooks e Configurações.
- As cores do checklist ficam como bolinhas na barra dele.
- O modo simples não mostra mais os textos (títulos) do canvas como abas.
- Um travamento da janela fica registrado no log, com a parte do app em que estava.

### Fixes

- Um portal aberto escondido (outro workspace) podia deixar rastros de quadros antigos no canvas até ser reaberto.
- As cores dos métodos do cliente de API seguem o tema.

## 0.1.41 (2026-11-25)

### New

- Card Git numa pasta sem Git: "Iniciar Git aqui" ou "Escolher pasta" (outra pasta com repositório, guardada no card).
- O card Git mostra as linhas adicionadas e removidas: por arquivo e no total.

## 0.1.40 (2026-11-25)

### New

- Lembretes do calendário: 10 minutos antes de um evento, uma notificação do Windows e uma no Orkestri.
- As caixas do calendário abrem onde você clicou; + Novo abre logo abaixo do botão.

## 0.1.39 (2026-11-25)

### New

- Calendário: clique num evento para ver os detalhes (horário, local, anotações, link da reunião, abrir no Google Agenda); "+N mais" mostra o dia inteiro.

## 0.1.38 (2026-11-25)

### Fixes

- Calendário: Entrar com Google abre direto a página de login do Google; não tem mais nada para colar.

## 0.1.37 (2026-11-25)

### New

- Um agente conectado ao Cliente de API envia as requisições pelo cartão e lê a resposta.
- Um agente conectado ao cartão do celular vê uma imagem da tela.
- O fluxo de imagens conecta as imagens que faz aos agentes conectados a ele.
- Calendário com Google: um evento criado no cartão (ou por um agente) é salvo também no Google. Entre de novo para permitir.

## 0.1.36 (2026-11-25)

### Fixes

- Os agentes conectados aos cartões novos conseguem usá-los: o cartão Git informa o repositório e as mudanças, o fluxo de imagens pode ser ajustado com `orkestri card`.
- Os agentes nos terminais conhecem os comandos do Orkestri (alguns tentavam os do Maestri).
- O cartão do celular pega sozinho o emulador ou o aparelho, então um agente consegue iniciar um emulador e usar no cartão.

## 0.1.35 (2026-11-25)

### New

- Checklist: editar um item com clique duplo, tamanho e cor do texto na barra dela, linhas que quebram, barra de progresso que cresce animada, tudo nas cores do tema.
- Tarefas (kanban): o cartão acompanha o mouse ao arrastar; criar, renomear e excluir colunas.
- Um cartão Git só (o Diff dentro dele) com Pull, Push, Fetch, Commit e o diff com número de linha.
- Cliente de API como o Postman: Params, Auth (Bearer, Basic, API Key), Headers, Body, Variáveis; importa a auth e as variáveis do Postman.
- Calendário: entrar com Google (com o seu app do Google Cloud), eventos repetidos incluídos.
- Notas: Ctrl+V cola uma imagem ou arquivos copiados; a imagem dentro da nota muda de tamanho pelo canto.
- Clique direito › Adicionar tem os cartões dos módulos (Checklist a um clique); o Bot foi para Código.
- @ e @@: "Criar Desenho" faz um quadro em que o agente desenha; os cartões conectados mostram os ícones da barra.
- A barra do portal pesquisa no Google o que não é site; portais novos compartilham os logins do perfil (Configurações › Dados).
- A voz do Orkestri fala português do Brasil (clique Baixar de novo em Configurações › Geral › Voz).
- O fluxo de imagens aceita Antigravity (e Gemini CLI com nanobanana) além do Codex.

### Fixes

- O botão Usar computador em Configurações › Agentes funciona (estava Indisponível).
- Vozes OpenAI e ElevenLabs: só uma chave de verdade é guardada, a recusa do provedor aparece, a voz da OpenAI toca.
- O WhatsApp não instala nada antes de você permitir no cartão.
- O X da checklist não pisca mais; a barra do portal não puxa mais o foco de volta.
- O lápis do navegador não redimensiona mais a página.
- Os cartões novos seguem as cores do tema.

## 0.1.34 (2026-11-24)

### New

- O `@` ganhou "Criar e conectar": Tarefas, Checklist, Calendário, Celular, Git, Diff, Cliente de API, Fluxo de imagens, Bot e Design aparecem ao lado do terminal, já conectados e mencionados na mensagem.

### Fixes

- Os cartões novos aparecem pelo nome nas conexões (não mais como "Item").

## 0.1.33 (2026-11-24)

### Fixes

- Um terminal descarregado não tenta recuperar a conversa quando é carregado de novo; uma conversa nova aberta num terminal que tinha voltado ao shell é recuperada normalmente.

## 0.1.32 (2026-11-24)

### Fixes

- Um terminal em que o agente já tinha sido encerrado (de volta ao shell) não tenta mais recuperar a conversa antiga ao reabrir.

## 0.1.31 (2026-11-24)

### New

- Orkestri reabre sozinho se fechar por erro, e retoma as conversas dos agentes; cada vez que abre, grava um log em `logs` do perfil (e um arquivo de diagnóstico se travar).
- Voz: Configurações › Geral › Voz escolhe quem fala (Orkestri no computador, vozes do Windows, OpenAI ou ElevenLabs), a voz e o tamanho da leitura; o ditado mostra que está gravando, para sozinho após 4 s de pausa e grava enquanto Ctrl+Espaço estiver pressionado.
- Com a barra encaixada, a caixa de texto do Claude Code e do Codex fica escondida (a linha de permissões e o modelo continuam).
- Notas: tamanhos de fonte de 10 a 32 e imagens dentro da nota.
- A barra junta Tarefas, Checklist e Calendário em "Tarefas e agenda"; o celular fica em Código. O pacote de voz aparece na Loja com o tamanho e Remover.

### Fixes

- As respostas lidas em voz alta funcionam no modo terminal e leem só a última resposta.
- O ClickUp abre na página em que você estava (não mais na de login); o botão direito abre o menu do ClickUp ou o do cartão.
- Editar Portal aceita cliques e digitação.
- Imagens, vídeos e PDFs colados se movem por qualquer parte do cartão.
- Retomar conversas vem ligado por padrão e não tenta retomar uma sessão vazia.

## 0.1.30 (2026-11-24)

### New

- Cartões novos, cada um um módulo que dá para desligar: Tarefas (kanban), Checklist, Calendário (com a sua Google Agenda), Dispositivo móvel (Android), Código (Git, Diff, Cliente de API), Fluxo de imagens, Bot (Telegram, Slack, WhatsApp) e Design.
- Nota nova: cores, fontes, barra de Markdown, arquivos e exportar PDF.
- Portais abrem vazios, testam responsividade em tamanhos de celular e tablet, escolhem um elemento da página, abrem o DevTools e pausam o agente.
- A barra de conversa pode ficar encaixada no terminal; uma bolinha nas laterais puxa conexão; duplo clique no canvas abre o Novo Terminal.
- Ditado e voz: fale com o terminal e ouça a resposta, em português.
- Os agentes controlam o computador com `orkestri computer`, e um cursor rosa "Orkestri" aparece enquanto mexem.
- As conversas do Claude Code, Codex e Antigravity voltam quando o Orkestri abre de novo, mesmo depois de um travamento.
- O Novo Terminal oferece os comandos para escolher, inclusive cada agente sem pedir permissão.
- Configurações › Canvas: fechar cartões com o X, a lixeira ou os dois; todo cartão tem X.

### Fixes

- Páginas nos portais ficaram bem mais leves (ClickUp) e continuam abertas ao trocar de workspace quando mantidas em segundo plano.
- O menu do botão direito da própria página funciona; o do cartão só abre onde a página não tem.
- A janela redimensiona pelas bordas.
- Links abrem no seu perfil do navegador (o Firefox não abre mais um vazio).
- Abrir o Orkestri enquanto ele está na bandeja mostra a janela.
- O foco não pula mais para o terminal embaixo de uma barra; as setas funcionam com a barra encaixada; selecionar copia em todos os terminais.
- Desligar um dos módulos novos não desliga mais outro.

### Extensions

- orkestri.warp-oss: Warp (open-source build) 1.2.2 mostra a barra de abas só ao passar o mouse.

## 0.1.29 (2026-11-24)

### New

- Ctrl+Z traz de volta cartões excluídos, com as conexões (um terminal roda o comando de novo); Ctrl+Shift+Z exclui de novo.

### Fixes

- Ctrl+V cola texto nos terminais (um endereço não colava no Claude Code).
- O modo conversa mostra a conversa atual do agente e recomeça depois de /clear ou /new (Claude Code, Codex; /clear pela barra da conversa em qualquer agente).
- No modo conversa, três pontinhos pulsam enquanto o agente trabalha, e as suas mensagens ficam legíveis no tema principal.

## 0.1.28 (2026-11-24)

### Fixes

- A página do portal não se reorganiza nem treme mais ao dar zoom no canvas: ela é desenhada junto com o cartão e mantém o layout; Ctrl+roda e Ctrl+mais e menos na página dão zoom só nela, e o cartão lembra esse zoom.
- Os terminais não pulam mais ao mexer o canvas (o Claude Code se redesenhava em alguns cartões).
- Ctrl+V de um arquivo ou vídeo copiado cola o caminho em qualquer terminal; o caminho de uma imagem vira [Image #n] no Claude Code.
- Na barra de mensagem do terminal, Shift+Enter quebra a linha em vez de enviar.
- Na barra de mensagem, arquivos e textos longos colados ficam no meio do texto, onde foram colados, como as imagens, e mantêm um tamanho legível com o canvas afastado.

## 0.1.27 (2026-11-23)

### Fixes

- Um terminal selecionado (também ao parar o ponteiro sobre ele, com "Focar ao passar o mouse" ligado) já recebe o teclado sem clique.
- O histórico da área de transferência (Win+V) volta a andar com as setas enquanto se digita num terminal.

## 0.1.26 (2026-11-23)

### Fixes

- Os portais voltam a ficar ao vivo enquanto o canvas mexe. Em Configurações › Dados › Portais, "Foto da página enquanto o canvas mexe" troca para a foto.

## 0.1.25 (2026-11-23)

### Fixes

- Arrastar e dar zoom no canvas com muitos terminais abertos ficou bem mais suave (cerca de dez vezes menos trabalho por quadro com 17 terminais cheios).

## 0.1.24 (2026-11-23)

### New

- A visão de chat desenha fórmulas matemáticas, o HTML que os agentes escrevem (negrito, teclas, links, detalhes…) e código colorido.
- Um portal que o agente abre já fica conectado ao terminal dele.

## 0.1.23 (2026-11-23)

### New

- A visão de chat do terminal mostra o que o agente escreve do jeito certo: títulos, listas e caixas de tarefa, tabelas, código com botão de copiar, diffs coloridos, diagramas Mermaid desenhados, gráficos dos números de uma tabela e imagens, tudo nas cores do seu tema.
- A visão de chat abre com a barra de conversa pronta para digitar.

### Fixes

- Ctrl+Enter (ou Shift+Enter) quebra a linha no Claude Code e no Codex dentro do terminal.

## 0.1.22 (2026-11-23)

### Fixes

- Dar zoom no canvas sobre um portal não mostra mais a página se redimensionando: a foto fica até a página estar pronta no tamanho novo.

## 0.1.21 (2026-11-23)

### Fixes

- Os portais não ficam mais atrasados em relação ao canvas: enquanto você arrasta, dá zoom ou move um portal, ele mostra uma foto da página que anda junto com o cartão, e a página ao vivo volta assim que você para.
- Entrar com o Google (e outras janelas de login) dentro de um portal funciona: a janela abre à parte e fecha sozinha ao terminar.
- Ctrl+V de uma imagem no terminal agora chega ao Claude Code e ao Codex.
- Com "Confirmar antes de excluir" desligado, excluir cartões (Ctrl+W, Delete) também não pergunta.
- A linha de espera do Claude Code não balança mais para os lados.

## 0.1.20 (2026-11-23)

### Fixes

- Os portais de um espaço importado do Maestri mantêm o endereço (importe de novo para recuperar).

## 0.1.19 (2026-11-23)

### New

- Uma imagem colada, arrastada ou anexada na barra de conversa entra no texto onde está o cursor, como uma miniatura que aparece com animação; um clique mostra a imagem, e ela é enviada naquele lugar entre as palavras.
- Ctrl+clique numa imagem enviada a um terminal (o caminho dela, ou o `[Image #n]` do Claude Code) mostra a imagem sobre o terminal.

### Fixes

- Um espaço de trabalho grande (como um importado do Maestri) não deixa mais o canvas lento: notas e textos fora da vista não são desenhados, e o fundo de pontos ficou bem mais leve com o zoom afastado.

## 0.1.18 (2026-11-23)

### New

- As notas de versão em "O que há de novo" vêm no idioma do app: português ou inglês.

## 0.1.17 (2026-11-23)

### New

- A loja tem duas abas, Extensões e Temas: os temas ficam separados das extensões.
- Um app que você já tem instalado no computador (Zed, VSCodium, WezTerm) é usado como está, sem ser baixado de novo.

### Fixes

- Com o espaço de trabalho ou o terminal rodando no WSL, Procurar... abre nas pastas da distribuição e preenche o caminho Linux.

## 0.1.16 (2026-11-23)

### New

- Importar Espaço de Trabalho… também abre um espaço exportado pelo Maestri (`.maestri`), com seus cartões, conexões e notas.

### Fixes

- A caixa de arquivos (anexar, importar, exportar) abre na sua Área de Trabalho, Documentos e Downloads, não mais numa pasta do perfil do Orkestri que não existe.
- O pulso da conexão ficou um pouco mais lento, com um rastro mais longo.

## 0.1.15 (2026-11-23)

### New

- Animação das conexões: a mensagem corre pela conexão e volta (Pulso, com uma cauda longa que se apaga), como uma bolinha, ou a linha inteira brilha (Brilho); Normal mantém a linha sólida. Escolha em Ajustes ou na central de temas; um tema pode trazer a sua.
- A central de temas tem uma aba Tela com prévias da grade, do fundo e da animação das conexões.

### Fixes

- O Codex não vê mais a skill do Maestri, só a do Orkestri.
- A roda do mouse rola dentro do terminal do Codex.

## 0.1.14 (2026-11-22)

### New

- Terminais no WSL: um espaço de trabalho ou um terminal sozinho pode rodar numa distro WSL (Executa em), lado a lado com terminais do Windows no mesmo canvas, e o comando `orkestri` (ask, reply, notes, open, draw) funciona dentro dele.
- O instalador deixa escolher a pasta (Alterar pasta…); uma atualização fica onde o Orkestri está instalado.
- Uma versão portátil: `Orkestri-<versão>-portable.zip` ao lado do instalador em cada versão. Descompacte em qualquer lugar e abra `Orkestri\app\Orkestri.exe`; os dados ficam na mesma pasta.

### Fixes

- A visão simples lista um agente aberto à mão num terminal criado no canvas (`claude` digitado num shell).
- A marca de um agente na visão simples gira só enquanto a tela dele muda, não enquanto espera no prompt ou por uma resposta; o aviso de "terminou de trabalhar" segue a mesma regra.

## 0.1.13

### New

- Mais dois fundos, fumaça e névoa: fumaça grande e suave passando devagar atrás do canvas ou de um terminal, na cor do tema, sem emenda nem repetição visível; os dois pesam pouco no processador no modo Econômico.
- Um fundo de pontos no canvas: Ajustes › Geral › Tela › Fundo › Pontos desenha um ponto suave em cada cruzamento da grade em vez de linhas.

## 0.1.12

### New

- O Orkestri tem cara própria: o novo tema padrão usa as cores do logo (Escuro e Claro continuam), assim como a introdução, o instalador, a janela de atualização e o painel "O que há de novo", que agora separa novidades, correções e novas extensões.
- Fundos: uma imagem, um GIF ou um vídeo atrás do canvas e atrás de um terminal, ou um de oito modelos animados; o modo Econômico mantém CPU e memória baixas, e as animações pausam quando a janela não está em uso.
- A visão simples lista seus agentes na barra lateral, por espaço de trabalho, com o ícone do programa, o estado e o tempo desde a última atividade; agentes conectados ficam juntos.
- Um terminal pode abrir um arquivo ou uma foto no canvas (`orkestri open`, `orkestri shot`) e desenhar num quadro branco (`orkestri draw` com um SVG, lido de volta com `orkestri see`).
- `@@` dentro de um terminal mostra o menu `@` inteiro da barra de conversa.
- Os portais guardam seus logins: os cookies de sessão duram, o navegador oferece salvar senhas, e cada portal escolhe onde fica o login (só dele, do espaço de trabalho ou de todos), com "Esquecer login".
- O menu do espaço de trabalho funciona: Mostrar Terminais, Fixar, Editar, Duplicar, Exportar, Importar e Descarregar.
- Os medidores de uso mostram só os agentes presentes, e o Antigravity entra junto com Claude e Codex; o tamanho do texto das células do Jupyter pode ser mudado.

### Fixes

- Uma página que trava, abre um diálogo ou pede permissão não congela mais o Orkestri: cada uma aparece numa faixa no seu cartão.
- Todo envio por uma conexão acende ela, e a seleção do lápis do navegador chega aos terminais de extensões como o Warp.
- Copiar ao selecionar começa onde você clica, e Selecionar tudo também copia.
- A janela pode ser movida durante a introdução e atrás de diálogos.
- Apagar um portal e limpar os dados dos portais agora apagam de verdade a pasta do login.

### Extensions

- orkestri.drawio: draw.io num cartão, montado pelos agentes com `orkestri code`.
- orkestri.warp-oss: o Warp abre na pasta do espaço de trabalho e segue o zoom do canvas.
- orkestri.wezterm: o WezTerm ensina os agentes a usar `orkestri open` e `orkestri draw`.
- orkestri.alacritty: o Alacritty ensina os agentes a usar `orkestri open` e `orkestri draw`.

## 0.1.11 (2026-11-20)

### New

- Uma loja na barra lateral: instale extensões e temas; instalar um pacote já deixa tudo pronto de uma vez.
- O modo chat lê sozinho o que o Claude Code e o Codex dizem: sem skill e sem `orkestri say`.
- A visão simples: páginas, divisões, abas como as do navegador, cartões conectados como grupos de abas, todo tipo de cartão.
- Mencione terminais, notas e conexões de dentro de um terminal com `@@` (Ctrl+Shift+2).
- `orkestri ask` de um `/comando` espera o turno do agente terminar; `orkestri recruit --replace` existe, e `--raw "\n"` aperta Enter.
- Uma central de temas com edição ao vivo, um guia de temas e mais temas.
- A introdução segue as cores do logo, e os atalhos de sempre funcionam (Ctrl+W e os outros).

### Fixes

- Os terminais, inclusive os das extensões, usam o seu login do Claude Code e do Codex: já abrem conectados às suas assinaturas.
- Os terminais abrem na pasta do espaço de trabalho.
- O Warp segue o zoom do canvas, e as menções funcionam nos terminais dele.
- O lápis do navegador não encolhe mais a página.
- Uma conexão em uso tem cor própria (o token `link_active`).

### Extensions

- orkestri.vscodium: IDEs no estilo VS Code (VSCodium), cada uma na própria janela dentro de um cartão.
- orkestri.zed: Zed, o editor de código, na própria janela dentro de um cartão.
- orkestri.wezterm: WezTerm, o terminal rápido, dentro de um cartão.
- orkestri.alacritty: Alacritty, o terminal leve, dentro de um cartão.
- orkestri.warp-oss: o terminal de código aberto do Warp dentro de um cartão, com o zoom do canvas.
- orkestri.n8n: fluxos do n8n montados com blocos no canvas.
- orkestri.jupyter: células de notebook Jupyter, Python num kernel de verdade, ligadas em pipelines.
- orkestri.lucid-volcano: Lucid Volcano, um tema em cinzas ou azul-marinho com um destaque rosa-avermelhado.
- orkestri.duck-mode: Duck Mode, um tema quase preto com roxo e amarelo, ou ardósia com dourado.

## 0.1.1 (2026-11-19)

- Os agentes leem o console do navegador de um portal (`orkestri portal logs`), e podem arrastar, focar e limpar campos numa página.
- As notas são lidas e editadas por número de linha (`orkestri note read "N" 10 20`, `note edit --lines`), economizando tokens em notas longas.
- `orkestri check "Nome" [linhas]` escolhe quanto da tela de um terminal ler.

## 0.1.0 (2026-11-19)

- O Orkestri agora é um programa só, escrito em Rust: sem Electron, abre mais rápido, mais leve na memória.
- Atualizações para todos: o Orkestri confere as versões públicas, mostra o que há de novo, baixa a atualização,
  verifica a assinatura e instala quando reinicia. Seus dados ficam onde estão.
