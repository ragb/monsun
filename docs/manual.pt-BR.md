# Manual do Monsun

[English](manual.md) | [Português (Portugal)](manual.pt-PT.md) | Português (Brasil)

O Monsun reproduz e controla a música do seu servidor [Music Assistant](https://www.music-assistant.io/) no
Windows ou no macOS. Ele foi feito para ser usado com o teclado e um leitor de tela.

Índice:

- [Instalação](#instalação)
- [Primeiro uso](#primeiro-uso)
- [A janela](#a-janela)
- [Encontrar música](#encontrar-música)
- [Reproduzir música](#reproduzir-música)
- [A fila](#a-fila)
- [Reprodutores](#reprodutores)
- [Favoritos, biblioteca e playlists](#favoritos-biblioteca-e-playlists)
- [Podcasts e audiolivros](#podcasts-e-audiolivros)
- [Atalhos globais](#atalhos-globais)
- [Preferências](#preferências)
- [Quando algo dá errado](#quando-algo-dá-errado)
- [Todas as teclas](#todas-as-teclas)

As teclas deste manual são as do Windows. No macOS, use `Command` no lugar de `Ctrl` e `Option` no lugar de
`Alt`. Onde o manual diz área de notificação, o macOS tem a barra de menus.

Neste manual, um reprodutor é um dispositivo que toca música, como uma caixa de som ou este computador.

## Instalação

Você precisa de um servidor Music Assistant. O Monsun é testado com a versão 2.11.3.

### Windows

1. Baixe `monsun-<versão>-setup.exe` da [versão mais recente](https://github.com/ragb/monsun/releases/latest) e
   execute-o. Ele não precisa de direitos de administrador. Se o Windows disser que protegeu o computador,
   escolha Mais informações e depois Executar assim mesmo.
2. Escolha a pasta, se você quer um atalho na área de trabalho e se o Monsun inicia quando você entra no
   Windows.
3. Na última página, deixe marcado "Iniciar o Monsun agora".

Para atualizar, execute o instalador mais novo. Ele fecha o Monsun antes e mantém suas configurações.

Para desinstalar, use a lista de aplicativos instalados do Windows. Ele pergunta se você quer remover também
as configurações e a entrada salva.

### macOS

1. Baixe `monsun-<versão>-macos-universal.dmg` da [versão mais recente](https://github.com/ragb/monsun/releases/latest),
   abra-o e arraste o Monsun para Aplicativos. É preciso ter o macOS 11 ou mais recente.
2. Na primeira vez, o macOS se recusa a abri-lo. Feche a mensagem e escolha Abrir Mesmo Assim em Ajustes do
   Sistema > Privacidade e Segurança.
3. Quando o macOS perguntar, permita que o Monsun use a rede local. Ele precisa dela para chegar ao seu
   servidor.

Para desinstalar, primeiro desligue o início com o sistema, nas preferências. Depois saia do Monsun e mova-o
para o Lixo.

## Primeiro uso

1. **Escolha o servidor.** O Monsun mostra os que encontra na sua rede. Você também pode digitar um endereço,
   como `http://192.168.1.10:8095`.
2. **Entre na conta** de uma das formas que o servidor oferece:
   - com o Home Assistant, no navegador
   - com usuário e senha do Music Assistant
   - com um token de acesso, criado nas configurações do seu perfil no Music Assistant
3. **Responda a algumas perguntas:** se este computador é um reprodutor, o nome e a saída de som dele, se o
   Monsun inicia com o computador, se continua funcionando quando você fecha a janela e se você quer usar
   atalhos globais. Tudo isso pode ser mudado depois nas [preferências](#preferências).

Você continua conectado à conta. O Monsun usa uma conta por vez: para trocar, escolha Arquivo > Sair da conta
e entre de novo.

## A janela

Abaixo da barra de menus, que tem todos os comandos e suas teclas, a janela tem quatro áreas:

- **A barra de ferramentas:** Voltar, Atualizar, Ordenar, Filtrar, Fila e Reprodutores.
- **A barra lateral**, à esquerda: o campo de pesquisa e uma árvore com a tela inicial, as recomendações, tudo o que
  há na sua biblioteca, suas playlists e as pastas dos seus serviços de música.
- **A página:** o que você escolheu na barra lateral, ou abriu a partir dela.
- **O reprodutor**, embaixo: o que está tocando e a capa, Anterior, Reproduzir, Próxima, Ordem aleatória, Repetir, a
  posição, o volume e o reprodutor que você controla.

`F6` vai para a próxima área e `Shift+F6` para a anterior. No macOS, elas pulam a barra de ferramentas.

Um grupo de botões é uma única parada para o `Tab`. As setas andam dentro dele.

Abaixo de tudo está a barra de status, com a conexão ou a última mensagem, e o que o reprodutor deste computador
está fazendo. Se a conexão cair, uma mensagem acima da página diz por quê, com um botão para tentar de novo na hora.
Quando outra coisa não dá certo, uma mensagem aparece ali por dez segundos e depois fica na barra de status.

### A barra lateral

As setas andam pela árvore, e a página acompanha. `Enter` ou `Tab` vai para a página. A seta para a direita em
Playlists mostra cada uma delas.

### A tela inicial

O Monsun abre aqui. Ela mostra capas em fileiras, cada uma com um título: os podcasts e audiolivros que você não
terminou, o que ouviu por último e recomendações do servidor e dos serviços de música.

- As setas andam entre as capas, em todas as direções.
- `Home` e `End` vão para o começo e o fim de uma fileira, e `Ctrl+Home` e `Ctrl+End` para a primeira e a última capa.
- Digite o começo de um nome para ir até ele.
- Mostrar tudo, nas fileiras que terminam assim, abre tudo o que a fileira tem.

### Capas e tabelas

Os artistas, álbuns, playlists, estações de rádio, podcasts e audiolivros aparecem como capas. As faixas, os
episódios, a fila e os reprodutores são tabelas, com uma coluna para cada detalhe. No Windows, as linhas das tabelas
têm capas pequenas. Só mostra uma imagem o que a tem no servidor, e uma lista em que nada a tem é uma tabela. As setas
andam por umas e outras, e digitar o começo de um nome vai até ele.

Os favoritos, as recomendações, a pesquisa de tudo e os gêneros são como a tela inicial, com uma fileira para cada tipo.

### Artistas, álbuns, playlists e podcasts

Cada um tem uma página com a imagem e botões para reproduzir, reproduzir em ordem aleatória, adicionar aos favoritos e
mais. O que há dentro vem abaixo, e `Tab` vai até lá.

A página de um artista tem quatro abas: Álbuns, Faixas mais populares, Todas as faixas e Artistas semelhantes.
Pressione `Tab` para chegar a elas, e as setas para a esquerda e para a direita para mudar.

### Abrir

- `Enter` abre o item em que você está, ou reproduz se for uma faixa, uma estação de rádio ou um episódio.
- `Backspace` volta.
- `Alt+Home` volta para a tela inicial de qualquer lugar.
- A tecla do menu de contexto, ou `Shift+F10`, tem tudo o que você pode fazer com o item.

### Fechar a janela

Fechar a janela não para a música: o Monsun continua na área de notificação. Para sair, escolha Arquivo >
Sair, ou pressione `Ctrl+Q`. Este computador então deixa de ser um reprodutor.

## Encontrar música

### Pesquisar

Pressione `Ctrl+F` em qualquer lugar, ou use o campo de pesquisa da barra lateral. Digite e pressione `Enter`. O
campo Tipo, abaixo dele, limita a pesquisa a artistas, álbuns, faixas e outros.

### Pular para um nome

Em qualquer lista, digite o começo de um nome para ir até ele.

### Filtrar

Acima da maioria das listas há um campo Filtro. Pressione `Shift+Tab` na lista, ou `Ctrl+Shift+F`, e digite:
ficam só as linhas com esse texto.

- `Enter` vai para a lista.
- `Escape` traz todas as linhas de volta.

Você pode filtrar a biblioteca, o conteúdo de artistas, playlists e podcasts, e as pastas de um serviço
de música.

### Ordenar

`Ctrl+Shift+S` pergunta a ordem. As opções dependem da lista: nome, artista, álbum, mais novos, adicionados
recentemente, mais ouvidos, mais longos e outras.

Cada tipo de lista da biblioteca se lembra da sua ordem. Álbuns e playlists voltam à ordem original na próxima
vez que você os abrir. Até lá, ao reproduzir a partir de um deles, a música segue a ordem que você vê. Os
resultados da pesquisa e as recomendações não podem ser ordenados.

## Reproduzir música

Em uma faixa, `Enter` reproduz. Em um artista, álbum ou playlist, `Enter` abre e `Ctrl+Enter` reproduz.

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
| `F7`, `F9` | Faixa anterior, próxima faixa |
| `Shift+F7`, `Shift+F9` | Retroceder, avançar |
| `Ctrl+Seta para cima`, `Ctrl+Seta para baixo` | Volume |
| `Ctrl+M` | Silenciar ou reativar o som |
| `Ctrl+T` | Diz o que está tocando |

`Ctrl+4`, ou o botão embaixo na janela que diz o que está tocando, abre os controles do reprodutor: reprodutor, posição, volume, silenciar,
ordem aleatória, repetir, transição gradual e um botão para adicionar o que está tocando aos favoritos. `Escape` fecha os
controles.

A música vai para o reprodutor que você controla, que pode não ser este computador. Veja
[Reprodutores](#reprodutores).

### Teclas de mídia

As teclas de mídia do teclado, os botões do fone de ouvido e os controles de mídia do próprio sistema também
funcionam, sem configurar nada. No Windows, eles ficam nas configurações rápidas e na tela de bloqueio. No
macOS, ficam na Central de Controle, em "Reproduzindo Agora". Eles mostram o que está tocando e podem mudar a posição.

São para o reprodutor deste computador, seja qual for o que você controla na janela, e só enquanto ele estiver
tocando ou em pausa. Quando ele para, as teclas voltam para os seus outros programas.

## A fila

`Ctrl+2`, ou o botão Fila, mostra o que vai tocar.

- `Enter` reproduz a partir daquela faixa.
- `Delete` retira a faixa.
- `Alt+Seta para cima` e `Alt+Seta para baixo` mudam a faixa de lugar.
- `Backspace` volta para a sua música.

Dois botões acima dela salvam a fila como playlist e a esvaziam. `Shift+Tab` vai até eles.

O menu Fila também tem a ordem aleatória (`Ctrl+H`), a repetição, continuar com músicas parecidas no fim, salvar
a fila como playlist e esvaziá-la.

A **Transição gradual**, no mesmo menu, liga cada faixa à próxima sem corte. Ela vale para o reprodutor que você
controla, e fica desativada se ele não conseguir fazê-la. Em **Configurações da transição gradual** você escolhe como
ela é feita:

- **Padrão** abaixa uma faixa enquanto a próxima entra, durante o tempo que você escolher. A duração é a mesma para
  todos os reprodutores, e só aparece se a sua conta puder mudar as configurações do servidor.
- **Inteligente** segue o ritmo da música. Só aparece se o seu servidor conseguir fazê-la.

Mudar a forma da transição interrompe a música desse reprodutor por um momento.

## Reprodutores

`Ctrl+3`, ou o botão Reprodutores, mostra os seus reprodutores: este computador e todos os outros que a sua
conta pode usar. Cada um diz o que está fazendo, o volume e com quem toca.

### Escolher qual você controla

Pressione `Enter` em um reprodutor. A partir daí, tudo o que você reproduzir e todas as teclas de reprodução vão
para ele. `Ctrl+P` passa para o próximo reprodutor de qualquer lugar.

Na lista de reprodutores, `Espaço`, as teclas de volume e o menu Reprodutores valem para o reprodutor em que
você está, mesmo que controle outro. Em todos os outros lugares, valem para o que você controla. O primeiro item
do menu Reprodutores diz qual é.

### Tocar junto em vários reprodutores

- **Para juntar a outro reprodutor**, pressione `Ctrl+J` e escolha qual. Os que estão tocando aparecem primeiro.
- **Para escolher quem toca junto**, pressione `Ctrl+G` e marque os reprodutores que você quer. Funciona a partir
  de qualquer reprodutor do grupo.
- **Para voltar a tocar sozinho**, escolha Reprodutores > Deixar. Os outros continuam tocando.

Um reprodutor só oferece aqueles com que pode tocar junto.

### Mover a música

- **Mover a música para outro reprodutor** continua tocando em outro lugar, do mesmo ponto da fila.
- **Trazer a música para cá** faz o contrário: pega a música de outro reprodutor.

### Temporizador e ligar ou desligar

Reprodutores > Temporizador para dormir para a música depois de alguns minutos. Digite 0 para cancelar. Os
reprodutores que podem ser ligados e desligados têm isso no mesmo menu.

## Favoritos, biblioteca e playlists

- `Ctrl+D` adiciona o item aos favoritos, ou remove.
- `Ctrl+Shift+D` adiciona o que está tocando, onde quer que você esteja. No rádio, adiciona a música do momento,
  se a estação disser qual é e os seus serviços de música a tiverem. O Monsun diz qual música adicionou: ela é
  encontrada pelo nome, então confira se é a certa.
- Item > Adicionar ou remover da biblioteca faz o que diz.
- `Ctrl+L` adiciona uma faixa a uma playlist, ou a uma nova.

Em uma playlist que você pode alterar:

- `Alt+Seta para cima` e `Alt+Seta para baixo` mudam uma faixa de lugar. É preciso estar na ordem original da
  playlist e sem filtro.
- `Delete` retira a faixa da playlist.

Na lista de playlists, `Delete` remove aquela em que você está, depois de perguntar. Uma playlist feita no Music
Assistant é excluída de vez. Uma de um serviço de música só sai da sua biblioteca. As que foram feitas no Music
Assistant também podem ser renomeadas, no menu de contexto.

## Podcasts e audiolivros

- Item > Marcar como ouvido ou não ouvido registra o que você já ouviu.
- Exibir > Ocultar os episódios ouvidos deixa só os que você não ouviu.
- Reprodução > Velocidade toca de metade a três vezes a velocidade normal.

## Atalhos globais

Eles controlam a música a partir de qualquer programa. Ficam desligados até você ligá-los, no primeiro uso ou nas
preferências. São para o reprodutor deste computador, seja qual for o que você controla na janela:

| Tecla | O que faz |
| --- | --- |
| `Ctrl+Alt+Shift+Espaço` | Reproduzir ou pausar |
| `Ctrl+Alt+Shift+End` | Parar |
| `Ctrl+Alt+Shift+Page Up` | Faixa anterior |
| `Ctrl+Alt+Shift+Page Down` | Próxima faixa |
| `Ctrl+Alt+Shift+Seta para cima` | Aumentar o volume |
| `Ctrl+Alt+Shift+Seta para baixo` | Diminuir o volume |
| `Ctrl+Alt+Shift+M` | Silenciar ou reativar o som |
| `Ctrl+Alt+Shift+W` | Dizer o que está tocando |
| `Ctrl+Alt+Shift+S` | Mostrar ou ocultar a janela |

Para mudá-los, abra Preferências > Atalhos globais > Alterar os atalhos. Ali você também pode:

- dar uma tecla para adicionar o que está tocando aos favoritos, que no começo não tem nenhuma
- definir teclas para o reprodutor que você controla, na aba "Reprodutor selecionado"

Se outro programa já usar uma tecla, o Monsun diz qual.

## Preferências

`Ctrl+,` abre as preferências. Elas têm quatro abas.

**Geral**

- o idioma do Monsun. Ele muda na próxima vez que você iniciar o programa
- iniciar com o computador, oculto na área de notificação
- continuar ali quando a janela é fechada ou minimizada
- dizer cada nova faixa no reprodutor que você controla
- mostrar capas e fotos. Sem elas, as listas são todas tabelas. Muda na próxima vez que você iniciar o Monsun
- quanto muda cada toque nas teclas de volume, e quanto se avança ou retrocede

**Detalhes dos itens**

O que você ouve depois do nome de cada música, álbum e outros: artista, álbum, ano, duração, origem, qualidade do
som e mais. `Espaço` mostra ou oculta um, e `Alt+Seta para cima` e `Alt+Seta para baixo` mudam a ordem.

**Este computador**

- se é um reprodutor, o nome e a saída de som
- um atraso a compensar, em milissegundos. Aumente se este computador tocar atrasado em relação aos outros
  reprodutores, como pode acontecer com caixas de som Bluetooth

**Atalhos globais**

Liga, desliga e muda os atalhos.

## Quando algo dá errado

**O servidor não aparece.** Digite o endereço, com a porta, como `http://192.168.1.10:8095`. No macOS, confira se
o Monsun está permitido em Ajustes do Sistema > Privacidade e Segurança > Rede Local.

**Não há som.** Veja qual reprodutor você controla: a parte de baixo da janela diz. Se for este computador, confira a
saída de som nas preferências. A barra de status diz o que o reprodutor dele está fazendo.

**Este computador não está na lista de reprodutores.** Confira se "Usar este computador como reprodutor" está
ligado nas preferências.

**Um atalho não faz nada.** Confira se os atalhos globais estão ligados nas preferências. Se estiverem, outro
programa pode ter a mesma tecla: escolha outra.

**A música não está sincronizada com outro reprodutor.** Mude o atraso em Preferências > Este computador.

**Você quer relatar um problema.** Ajuda > Abrir a pasta de registros tem os arquivos que dizem o que aconteceu.

## Todas as teclas

### Em qualquer lugar

| Tecla | O que faz |
| --- | --- |
| `Ctrl+1`, `Ctrl+2`, `Ctrl+3` | Música, fila, reprodutores |
| `Ctrl+4` | Os controles do reprodutor |
| `Alt+Home` | A tela inicial |
| `F6`, `Shift+F6` | Próxima área, área anterior |
| `Ctrl+F` | Pesquisar |
| `Ctrl+Shift+F` | Filtrar |
| `Ctrl+Shift+S` | Ordenar |
| `F5` | Atualizar |
| `F7`, `F8`, `F9` | Faixa anterior, reproduzir ou pausar, próxima faixa |
| `Shift+F7`, `Shift+F8`, `Shift+F9` | Retroceder, parar, avançar |
| `Ctrl+Seta para cima`, `Ctrl+Seta para baixo`, `Ctrl+M` | Aumentar o volume, diminuir o volume, silenciar |
| `Ctrl+T` | Dizer o que está tocando |
| `Ctrl+Shift+D` | Adicionar o que está tocando aos favoritos |
| `Ctrl+H` | Ordem aleatória |
| `Ctrl+P` | Controlar o próximo reprodutor |
| `Ctrl+J` | Juntar a outro reprodutor |
| `Ctrl+G` | Reprodutores no grupo |
| `Ctrl+,` | Preferências |
| `Ctrl+W` | Ocultar na área de notificação |
| `Ctrl+Q` | Sair |

### Em um item

| Tecla | O que faz |
| --- | --- |
| `Enter` | Abrir, ou reproduzir uma faixa |
| `Backspace`, `Alt+Seta para a esquerda` | Voltar |
| `Ctrl+Enter` | Reproduzir |
| `Ctrl+Shift+Enter` | Reproduzir a seguir |
| `Shift+Enter` | Adicionar à fila |
| `Ctrl+D` | Adicionar ou remover dos favoritos |
| `Ctrl+L` | Adicionar a uma playlist |
| `Delete` | Retirar da fila ou da playlist, ou remover uma playlist |
| `Alt+Seta para cima`, `Alt+Seta para baixo` | Mudar de lugar, na fila ou em uma playlist |
| `Shift+F10` | Menu de contexto |

### Em um reprodutor

| Tecla | O que faz |
| --- | --- |
| `Enter` | Controlar |
| `Espaço` | Reproduzir ou pausar |
| `Shift+F10` | Menu de contexto |

## O nome

Monsun é a monção, palavra que outras línguas tomaram do português: o vento que os marinheiros esperavam para
atravessar o oceano. Este leva sua música pela casa.
