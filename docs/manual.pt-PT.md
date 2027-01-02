# Manual do Monsun

[English](manual.md) | Português (Portugal) | [Português (Brasil)](manual.pt-BR.md)

O Monsun reproduz e controla a música do seu servidor [Music Assistant](https://www.music-assistant.io/)
a partir do Windows ou do macOS. Foi feito para se usar com o teclado e um leitor de ecrã.

Índice:

- [Instalar](#instalar)
- [Primeiro arranque](#primeiro-arranque)
- [A janela](#a-janela)
- [Encontrar música](#encontrar-música)
- [Reproduzir música](#reproduzir-música)
- [A fila](#a-fila)
- [Leitores](#leitores)
- [Favoritos, biblioteca e playlists](#favoritos-biblioteca-e-playlists)
- [Podcasts e audiolivros](#podcasts-e-audiolivros)
- [Teclas de atalho globais](#teclas-de-atalho-globais)
- [Preferências](#preferências)
- [Quando algo corre mal](#quando-algo-corre-mal)
- [Todas as teclas](#todas-as-teclas)

As teclas deste manual são as do Windows. No macOS, use `Command` em vez de `Ctrl` e `Option` em vez de
`Alt`. Onde se lê área de notificação, o macOS tem a barra de menus.

Neste manual, um leitor é um dispositivo que toca música, como uma coluna ou este computador.

## Instalar

Precisa de um servidor Music Assistant. O Monsun é testado com a versão 2.11.3.

### Windows

1. Transfira `monsun-<versão>-setup.exe` da [versão mais recente](https://github.com/ragb/monsun/releases/latest) e
   execute-o. Não precisa de direitos de administrador. Se o Windows disser que protegeu o seu PC, escolha
   Mais informações e depois Executar mesmo assim.
2. Escolha a pasta, se quer um atalho no ambiente de trabalho e se o Monsun arranca quando entra no
   Windows.
3. Na última página, deixe marcado "Iniciar o Monsun agora".

Para atualizar, execute o instalador mais recente. Ele fecha primeiro o Monsun e mantém as suas
definições.

Para desinstalar, use a lista de aplicações instaladas do Windows. É-lhe perguntado se quer remover também
as definições e o início de sessão guardado.

### macOS

1. Transfira `monsun-<versão>-macos-universal.dmg` da [versão mais recente](https://github.com/ragb/monsun/releases/latest),
   abra-o e arraste o Monsun para Aplicações. Precisa do macOS 11 ou mais recente.
2. Da primeira vez, o macOS recusa abri-lo. Feche a mensagem e escolha Abrir na mesma em Definições do
   Sistema > Privacidade e segurança.
3. Quando o macOS perguntar, deixe o Monsun usar a rede local. Precisa dela para chegar ao seu servidor.

Para desinstalar, desligue primeiro o arranque com o sistema, nas preferências. Depois saia do Monsun e
mova-o para o Lixo.

## Primeiro arranque

1. **Escolha o servidor.** O Monsun mostra os que encontra na sua rede. Também pode escrever um endereço,
   como `http://192.168.1.10:8095`.
2. **Inicie sessão** de uma das formas que o servidor oferece:
   - com o Home Assistant, no navegador
   - com um nome de utilizador e palavra-passe do Music Assistant
   - com um token de acesso, criado nas definições do seu perfil no Music Assistant
3. **Responda a algumas perguntas:** se este computador é um leitor, o nome e a saída de som dele, se o
   Monsun arranca com o computador, se continua a funcionar quando fecha a janela e se quer usar teclas de
   atalho globais. Pode mudar tudo mais tarde nas [preferências](#preferências).

A sessão fica iniciada. O Monsun usa uma conta de cada vez: para mudar, escolha Ficheiro > Terminar a
sessão e inicie sessão de novo.

## A janela

Por baixo da barra de menus, que tem todos os comandos e as suas teclas, a janela tem quatro áreas:

- **A barra de ferramentas:** Voltar, Atualizar, Ordenar, Filtrar, Fila e Leitores.
- **A barra lateral**, à esquerda: o campo de pesquisa e uma árvore com o ecrã inicial, as recomendações, tudo o que
  há na sua biblioteca, as suas playlists e as pastas dos seus serviços de música.
- **A página:** o que escolheu na barra lateral, ou abriu a partir daí.
- **O leitor**, ao fundo: o que está a tocar e a capa, Anterior, Reproduzir, Seguinte, Ordem aleatória, Repetir, a
  posição, o volume e o leitor que controla.

`F6` passa à área seguinte e `Shift+F6` à anterior. No macOS, saltam a barra de ferramentas.

Um grupo de botões é uma só paragem para o `Tab`. As setas andam dentro dele.

Por baixo de tudo está a barra de estado, com a ligação ou a última mensagem, e o que o leitor deste computador
está a fazer. Se a ligação se perder, uma mensagem por cima da página diz porquê, com um botão para tentar logo
de novo. Quando outra coisa não resulta, aparece aí uma mensagem durante dez segundos, que depois fica na barra de
estado.

### A barra lateral

As setas andam pela árvore, e a página acompanha. `Enter` ou `Tab` vai para a página. A seta para a direita em
Playlists mostra cada uma delas.

### O ecrã inicial

O Monsun abre aqui. Mostra capas em filas, cada uma com um título: os podcasts e audiolivros que não acabou, o
que ouviu por último e recomendações do servidor e dos serviços de música.

- As setas andam entre as capas, em todas as direções.
- `Home` e `End` vão para o início e o fim de uma fila, e `Ctrl+Home` e `Ctrl+End` para a primeira e a última capa.
- Escreva o início de um nome para ir até ele.
- Mostrar tudo, nas filas que acabam assim, abre tudo o que a fila tem.

### Capas e tabelas

Os artistas, álbuns, playlists, estações de rádio, podcasts e audiolivros aparecem como capas. As faixas, os
episódios, a fila e os leitores são tabelas, com uma coluna para cada detalhe. No Windows, as linhas das tabelas têm
capas pequenas. Só mostra uma imagem o que a tem no servidor, e uma lista em que nada a tem é uma tabela. As setas
andam por umas e por outras, e escrever o início de um nome vai até ele.

Os favoritos, as recomendações, a pesquisa de tudo e os géneros são como o ecrã inicial, com uma fila para cada tipo.

### Artistas, álbuns, playlists e podcasts

Cada um tem uma página com a imagem e botões para o reproduzir, reproduzir por ordem aleatória, juntar aos favoritos e
mais. O que tem dentro vem por baixo, e `Tab` vai até lá.

A página de um artista tem quatro separadores: Álbuns, Faixas mais populares, Todas as faixas e Artistas semelhantes.
Prima `Tab` para chegar a eles, e as setas para a esquerda e para a direita para mudar.

### Abrir

- `Enter` abre o item em que está, ou reproduz se for uma faixa, uma estação de rádio ou um episódio.
- `Backspace` volta atrás.
- `Alt+Home` volta ao ecrã inicial a partir de qualquer sítio.
- A tecla do menu de contexto, ou `Shift+F10`, tem tudo o que pode fazer com o item.

### Fechar a janela

Fechar a janela não para a música: o Monsun continua na área de notificação. Para sair, escolha Ficheiro >
Sair, ou prima `Ctrl+Q`. Este computador deixa então de ser um leitor.

## Encontrar música

### Pesquisar

Prima `Ctrl+F` em qualquer sítio, ou use o campo de pesquisa da barra lateral. Escreva e prima `Enter`. O
campo Tipo, por baixo, limita a pesquisa a artistas, álbuns, faixas e outros.

### Saltar para um nome

Em qualquer lista, escreva o início de um nome para ir até ele.

### Filtrar

Por cima da maior parte das listas há um campo Filtro. Prima `Shift+Tab` na lista, ou `Ctrl+Shift+F`, e
escreva: só ficam as linhas com esse texto.

- `Enter` vai para a lista.
- `Escape` traz todas as linhas de volta.

Pode filtrar a biblioteca, o conteúdo de artistas, playlists e podcasts, e as pastas de um serviço
de música.

### Ordenar

`Ctrl+Shift+S` pergunta a ordem. As opções dependem da lista: nome, artista, álbum, mais novos, adicionados
há menos tempo, mais ouvidos, mais longos e outras.

Cada tipo de lista da biblioteca lembra-se da sua ordem. Os álbuns e as playlists voltam à ordem original da
próxima vez que os abrir. Até lá, ao reproduzir a partir de um deles, a música segue a ordem que vê. Os
resultados da pesquisa e as recomendações não podem ser ordenados.

## Reproduzir música

Numa faixa, `Enter` reproduz. Num artista, álbum ou playlist, `Enter` abre e `Ctrl+Enter` reproduz.

| Tecla | O que faz |
| --- | --- |
| `Ctrl+Enter` | Reproduz agora |
| `Ctrl+Shift+Enter` | Reproduz depois da faixa atual |
| `Shift+Enter` | Adiciona ao fim da fila |

Item > Iniciar uma rádio a partir disto reproduz música parecida.

Enquanto algo toca:

| Tecla | O que faz |
| --- | --- |
| `F8` | Reproduzir ou pausar |
| `Shift+F8` | Parar |
| `F7`, `F9` | Faixa anterior, faixa seguinte |
| `Shift+F7`, `Shift+F9` | Recuar, avançar |
| `Ctrl+Seta para cima`, `Ctrl+Seta para baixo` | Volume |
| `Ctrl+M` | Silenciar ou repor o som |
| `Ctrl+T` | Diz o que está a tocar |

`Ctrl+4`, ou o botão ao fundo da janela que diz o que está a tocar, abre os controlos do leitor: leitor, posição, volume, silenciar,
ordem aleatória, repetir, transição gradual e um botão para adicionar o que está a tocar aos favoritos. `Escape` fecha-os.

A música vai para o leitor que controla, que pode não ser este computador. Veja [Leitores](#leitores).

### Teclas multimédia

As teclas multimédia do teclado, os botões dos auscultadores e os controlos multimédia do próprio sistema
também funcionam, sem configurar nada. No Windows, estes estão nas definições rápidas e no ecrã de bloqueio. No
macOS, estão na Central de Controlo, em "A reproduzir". Mostram o que está a tocar e podem mudar a posição.

São para o leitor deste computador, seja qual for o que controla na janela, e só enquanto ele estiver a tocar ou
em pausa. Quando para, as teclas voltam para os seus outros programas.

## A fila

`Ctrl+2`, ou o botão Fila, mostra o que vai tocar.

- `Enter` reproduz a partir dessa faixa.
- `Delete` retira-a.
- `Alt+Seta para cima` e `Alt+Seta para baixo` mudam-na de lugar.
- `Backspace` volta à sua música.

Dois botões por cima guardam a fila como playlist e esvaziam-na. `Shift+Tab` vai até eles.

O menu Fila tem também a ordem aleatória (`Ctrl+H`), a repetição, continuar com música semelhante no fim,
guardar a fila como playlist e esvaziá-la.

A **Transição gradual**, no mesmo menu, liga cada faixa à seguinte sem corte. É para o leitor que controla, e fica
desativada se esse leitor não a conseguir fazer. Em **Definições da transição gradual** escolhe como é feita:

- **Normal** baixa uma faixa enquanto a seguinte entra, durante o tempo que escolher. A duração é a mesma para todos
  os leitores, e só aparece se a sua conta puder mudar as definições do servidor.
- **Inteligente** segue o ritmo da música. Só aparece se o seu servidor a conseguir fazer.

Mudar a forma da transição interrompe a música desse leitor por um momento.

## Leitores

`Ctrl+3`, ou o botão Leitores, mostra os seus leitores: este computador e todos os outros que a sua conta
pode usar. Cada um diz o que está a fazer, o volume e com quem toca.

### Escolher o que controla

Prima `Enter` num leitor. A partir daí, tudo o que reproduzir e todas as teclas de reprodução vão para ele.
`Ctrl+P` passa ao leitor seguinte a partir de qualquer sítio.

Na lista de leitores, `Espaço`, as teclas de volume e o menu Leitores são sobre o leitor em que está, mesmo
que controle outro. Em todo o resto, são sobre o que controla. O primeiro item do menu Leitores diz qual é.

### Tocar em conjunto em vários leitores

- **Para juntar a outro leitor**, prima `Ctrl+J` e escolha qual. Os que estão a tocar aparecem primeiro.
- **Para escolher quem toca em conjunto**, prima `Ctrl+G` e marque os leitores que quer. Funciona a partir
  de qualquer leitor do grupo.
- **Para voltar a tocar sozinho**, escolha Leitores > Deixar. Os outros continuam a tocar.

Um leitor só oferece aqueles com que pode tocar em conjunto.

### Passar a música

- **Passar a música para outro leitor** continua a tocar noutro sítio, a partir do mesmo ponto da fila.
- **Trazer a música para aqui** faz o contrário: vai buscar a música de outro leitor.

### Temporizador e ligar ou desligar

Leitores > Temporizador para adormecer para a música ao fim de alguns minutos. Escreva 0 para o cancelar. Os
leitores que se podem ligar e desligar têm isso no mesmo menu.

## Favoritos, biblioteca e playlists

- `Ctrl+D` adiciona o item aos favoritos, ou remove-o.
- `Ctrl+Shift+D` adiciona o que está a tocar, onde quer que esteja. Na rádio, adiciona a música que está a
  dar, se a estação disser qual é e os seus serviços de música a tiverem. O Monsun diz-lhe que música
  adicionou: é encontrada pelo nome, por isso confirme que é a certa.
- Item > Adicionar ou remover da biblioteca faz o que diz.
- `Ctrl+L` adiciona uma faixa a uma playlist, ou a uma nova.

Numa playlist que possa alterar:

- `Alt+Seta para cima` e `Alt+Seta para baixo` mudam uma faixa de lugar. É preciso estar na ordem original da
  playlist e sem filtro.
- `Delete` retira-a da playlist.

Na lista de playlists, `Delete` remove aquela em que está, depois de perguntar. Uma playlist feita no Music
Assistant é eliminada de vez. Uma de um serviço de música só sai da sua biblioteca. Às que foram feitas no
Music Assistant também pode mudar o nome, no menu de contexto.

## Podcasts e audiolivros

- Item > Marcar como ouvido ou não ouvido regista o que já ouviu.
- Ver > Ocultar os episódios ouvidos deixa só os que não ouviu.
- Reprodução > Velocidade toca de metade a três vezes a velocidade normal.

## Teclas de atalho globais

Controlam a música a partir de qualquer programa. Estão desligadas até as ligar, no primeiro arranque ou nas
preferências. São para o leitor deste computador, seja qual for o que controla na janela:

| Tecla | O que faz |
| --- | --- |
| `Ctrl+Alt+Shift+Espaço` | Reproduzir ou pausar |
| `Ctrl+Alt+Shift+End` | Parar |
| `Ctrl+Alt+Shift+Page Up` | Faixa anterior |
| `Ctrl+Alt+Shift+Page Down` | Faixa seguinte |
| `Ctrl+Alt+Shift+Seta para cima` | Aumentar o volume |
| `Ctrl+Alt+Shift+Seta para baixo` | Diminuir o volume |
| `Ctrl+Alt+Shift+M` | Silenciar ou repor o som |
| `Ctrl+Alt+Shift+W` | Dizer o que está a tocar |
| `Ctrl+Alt+Shift+S` | Mostrar ou ocultar a janela |

Para as mudar, abra Preferências > Teclas de atalho globais > Alterar as teclas de atalho. Aí também pode:

- dar uma tecla a adicionar o que está a tocar aos favoritos, que de início não tem nenhuma
- definir teclas para o leitor que controla, no separador "Leitor selecionado"

Se outro programa já usar uma tecla, o Monsun diz-lhe qual.

## Preferências

`Ctrl+,` abre-as. Têm quatro separadores.

**Geral**

- o idioma do Monsun. Muda da próxima vez que o iniciar
- arrancar com o computador, oculto na área de notificação
- continuar aí quando a janela é fechada ou minimizada
- dizer cada nova faixa no leitor que controla
- mostrar capas e fotografias. Sem elas, as listas são todas tabelas. Muda da próxima vez que iniciar o Monsun
- quanto muda cada toque nas teclas de volume, e quanto se avança ou recua

**Detalhes dos itens**

O que ouve depois do nome de cada música, álbum e outros: artista, álbum, ano, duração, origem, qualidade do
som e mais. `Espaço` mostra ou oculta um, e `Alt+Seta para cima` e `Alt+Seta para baixo` mudam a ordem.

**Este computador**

- se é um leitor, o nome e a saída de som
- um atraso a compensar, em milissegundos. Aumente-o se este computador tocar atrasado em relação aos outros
  leitores, como pode acontecer com colunas Bluetooth

**Teclas de atalho globais**

Liga-as ou desliga-as, e muda-as.

## Quando algo corre mal

**O servidor não aparece.** Escreva o endereço, com a porta, como `http://192.168.1.10:8095`. No macOS,
confirme que o Monsun está permitido em Definições do Sistema > Privacidade e segurança > Rede local.

**Não há som.** Veja que leitor controla: o fundo da janela diz qual é. Se for este computador,
confirme a saída de som nas preferências. A barra de estado diz o que o leitor dele está a fazer.

**Este computador não está na lista de leitores.** Confirme que "Usar este computador como leitor" está
ligado nas preferências.

**Uma tecla de atalho não faz nada.** Confirme que as teclas de atalho globais estão ligadas nas
preferências. Se estiverem, outro programa pode ter a mesma tecla: escolha outra.

**A música não está a tempo com outro leitor.** Mude o atraso em Preferências > Este computador.

**Quer comunicar um problema.** Ajuda > Abrir a pasta de registos tem os ficheiros que dizem o que
aconteceu.

## Todas as teclas

### Em qualquer sítio

| Tecla | O que faz |
| --- | --- |
| `Ctrl+1`, `Ctrl+2`, `Ctrl+3` | Música, fila, leitores |
| `Ctrl+4` | Os controlos do leitor |
| `Alt+Home` | O ecrã inicial |
| `F6`, `Shift+F6` | Área seguinte, área anterior |
| `Ctrl+F` | Pesquisar |
| `Ctrl+Shift+F` | Filtrar |
| `Ctrl+Shift+S` | Ordenar |
| `F5` | Atualizar |
| `F7`, `F8`, `F9` | Faixa anterior, reproduzir ou pausar, faixa seguinte |
| `Shift+F7`, `Shift+F8`, `Shift+F9` | Recuar, parar, avançar |
| `Ctrl+Seta para cima`, `Ctrl+Seta para baixo`, `Ctrl+M` | Aumentar o volume, diminuir o volume, silenciar |
| `Ctrl+T` | Dizer o que está a tocar |
| `Ctrl+Shift+D` | Adicionar o que está a tocar aos favoritos |
| `Ctrl+H` | Ordem aleatória |
| `Ctrl+P` | Controlar o leitor seguinte |
| `Ctrl+J` | Juntar a outro leitor |
| `Ctrl+G` | Leitores no grupo |
| `Ctrl+,` | Preferências |
| `Ctrl+W` | Ocultar na área de notificação |
| `Ctrl+Q` | Sair |

### Num item

| Tecla | O que faz |
| --- | --- |
| `Enter` | Abrir, ou reproduzir uma faixa |
| `Backspace`, `Alt+Seta para a esquerda` | Voltar atrás |
| `Ctrl+Enter` | Reproduzir |
| `Ctrl+Shift+Enter` | Reproduzir a seguir |
| `Shift+Enter` | Adicionar à fila |
| `Ctrl+D` | Adicionar ou remover dos favoritos |
| `Ctrl+L` | Adicionar a uma playlist |
| `Delete` | Retirar da fila ou da playlist, ou remover uma playlist |
| `Alt+Seta para cima`, `Alt+Seta para baixo` | Mudar de lugar, na fila ou numa playlist |
| `Shift+F10` | Menu de contexto |

### Num leitor

| Tecla | O que faz |
| --- | --- |
| `Enter` | Controlá-lo |
| `Espaço` | Reproduzir ou pausar |
| `Shift+F10` | Menu de contexto |

## O nome

Monsun é a monção, palavra que outras línguas foram buscar ao português: o vento que os marinheiros esperavam
para atravessar o oceano. Este leva a sua música pela casa.
