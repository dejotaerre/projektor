# Projektor

**Seus filmes, séries e músicas em um só lugar. Assista e ouça no Linux ou transmita para TVs e TV boxes compatíveis.**

[English](../README.md) · [Español](README.es.md)

> Versão preliminar, distribuída como código-fonte. Testada no CachyOS com GNOME. Ainda não há pacotes binários.

![Página inicial](images/home.png)

## Chaves de API

**Você não precisa de chaves para reproduzir arquivos locais.** Para usar os recursos online, configure suas próprias credenciais:

- **TMDB:** identificação, sinopses, capas e biografias.
- **OpenSubtitles.com:** download automático de legendas com correspondência exata. Atualmente, a busca automática é apenas por legendas em espanhol.

Sem chaves, a reprodução e os metadados, imagens e legendas locais continuam disponíveis. Não incluímos chaves compartilhadas. Não é necessário saber programar: **[siga o guia passo a passo](API_KEYS.pt-BR.md)**. Os provedores têm condições e limites próprios; uma chave não garante resultados ou downloads ilimitados.

## Recursos

Filmes, séries, músicas e videoclipes; favoritos; Continuar assistindo; perfis de atores e diretores; filtros por gênero; identificação manual; personalização de legendas com prévia; preferências e faixas lembradas por título.

Interface em inglês, espanhol e português do Brasil. Novos metadados priorizam o idioma escolhido, completando campos ausentes em inglês. O idioma dos títulos é independente: você pode manter os nomes em inglês e usar a interface em português. Metadados já importados são preservados.

![Detalhes do filme](images/movie.png)

## Instalação

Estes passos são para **Arch Linux / CachyOS**. Esta versão precisa ser compilada: transformar o código-fonte em um programa executável. Ainda não há instalador para baixar. Requer Rust 1.92+, GTK4 4.12+ e libadwaita 1.6+; outras distribuições precisam das dependências equivalentes e ainda não foram validadas.

Abra o aplicativo **Terminal**. Cole um comando por vez, pressione Enter e espere o terminal voltar a aceitar comandos antes de continuar. Se ocorrer um erro, pare nesse passo.

**1. Instale as ferramentas e bibliotecas** (é necessário acesso à Internet):

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv clang pkgconf python python-pychromecast ffmpeg git
```

Se solicitado, digite a senha do seu usuário Linux; os caracteres podem não aparecer. Confira e confirme a instalação dos pacotes. Somente este passo usa permissões de administrador.

**2. Baixe Projektor e entre na pasta:**

```sh
git clone https://github.com/dejotaerre/projektor.git
cd projektor
```

**3. Compile o programa:**

```sh
cargo build --locked --release
```

A primeira compilação baixa dependências e pode levar vários minutos. Aguarde a mensagem `Finished` sem erros antes de continuar.

**4. Instale para seu usuário**, sem `sudo`:

```sh
python3 scripts/install.py
```

A mensagem esperada é `Installed:`. Abra **Projektor** pelo menu de aplicativos. Se ainda não aparecer, execute:

```sh
~/.local/bin/projektor
```

Mantenha a pasta baixada para futuras compilações. As chaves de API são inseridas no Projektor, nunca nesses comandos.

### Primeira abertura

1. Abra **Configurações** pela engrenagem no topo e selecione **Bibliotecas**.
2. Para obter informações e capas desde a primeira verificação, configure antes os serviços com o [guia de chaves](API_KEYS.pt-BR.md). É opcional.
3. Escolha o tipo de conteúdo e adicione a pasta dos seus arquivos. Repita para cada pasta. Compartilhamentos NAS precisam estar montados e acessíveis pelo gerenciador de arquivos.
4. Execute a verificação das bibliotecas para a primeira carga; depois o serviço detecta novos vídeos mesmo com a janela fechada. Quando terminar, feche Configurações e abra um filme.
5. Para transmitir, use o ícone de transmissão e escolha um receptor compatível conectado à mesma rede.

A biblioteca começa vazia. Filmes, capas, credenciais e histórico não são incluídos. As capturas mostram uma biblioteca de desenvolvimento.

![Configurações](images/settings.png)

## Menu do título e legendas alternativas

O menu **⋮** nas capas e fichas reúne reprodução, transmissão, visto/não visto, favoritos, identificação, informações de mídia e acesso à pasta do arquivo.

Em **⋮ → Gerenciar legendas…**, veja as faixas existentes e busque outras por título ou versão. Escolha espanhol, inglês, português do Brasil ou português, compare as versões e clique em **Baixar**. **Mais resultados** carrega outra página. A busca manual funciona mesmo quando já existem legendas; confira a sincronização com seu vídeo.

Cada download consome a cota do OpenSubtitles e adiciona um arquivo separado ao lado do vídeo, sem substituir os anteriores. A pasta precisa permitir gravação. Feche o diálogo e escolha a nova faixa ao reproduzir. A função busca e baixa alternativas; não edita o texto nem os tempos da legenda.

![Gerenciador de legendas (interface em espanhol)](images/subtitles.png)

## Reprodução e TV

Espaço/clique simples: pausar; F/F11/clique duplo: tela cheia; esquerda/direita: ±10 s; com Shift: ±30 s; cima/baixo: volume; M: silenciar; A/S: áudio/legendas; Escape: voltar.

Durante o filme, mova o mouse para mostrar os controles: o **ícone de transmissão fica no topo, ao lado da engrenagem**. Ele abre a seleção de dispositivo com a posição atual e as faixas compatíveis selecionadas. O PC pausa quando a TV confirma a reprodução; cancelar o diálogo não pausa o filme. Se houver uma transmissão ativa, seus controles serão abertos.

O serviço de transmissão continua quando a janela é fechada. Abra novamente para controlar a sessão. A reprodução automática segue coleções ordenadas, episódios ou recomendações da sua biblioteca. O PC deve continuar ligado e o NAS acessível. Encerrar a sessão ou desligar o PC pode interromper a reprodução. A transmissão usa HTTP temporário na rede local, porta 8765; nem todo TV box suporta Google Cast.

## Dados e licença

As chaves ficam em arquivos locais com permissões restritas, sem criptografia. Não publique configurações ou logs sem revisão. O serviço de vídeos é instalado ao abrir Projektor pela primeira vez, inicia ao entrar na sessão e continua com a janela fechada. Desative em **Configurações → Bibliotecas → Verificar em segundo plano**; a verificação manual e a transmissão continuam disponíveis. Verifica aproximadamente a cada 30 segundos após a verificação anterior, aguarda pelo menos 60 segundos sem alterações na cópia e preserva o catálogo se o NAS estiver desconectado. O PC precisa estar acordado e a sessão aberta. Pastas de música/áudio ainda exigem verificação manual. Downloads de legendas podem criar arquivos ao lado do vídeo quando há permissão; legendas existentes são preservadas. Algumas transmissões precisam de espaço temporário.

Consulte os [detalhes e limitações](../README.md). Código original sob [MIT](../LICENSE); dependências e imagens mantêm suas licenças: [avisos](../THIRD_PARTY.md). Projektor não fornece filmes nem concede direitos sobre eles.

This product uses the TMDB API but is not endorsed or certified by TMDB.

### Avaliações do IMDb e Rotten Tomatoes (opcional)

As notas são separadas: IMDb de 0 a 10 e Rotten Tomatoes como porcentagem de críticas positivas. O serviço **OMDb** exige uma chave diferente das chaves do TMDB e OpenSubtitles. Ela não é necessária para reproduzir vídeos nem para mostrar notas já importadas.

1. Abra [o cadastro do OMDb](https://www.omdbapi.com/apikey.aspx), escolha **FREE** (atualmente 1.000 consultas diárias), informe seu e-mail e preencha o formulário.
2. Siga as instruções de ativação recebidas por e-mail. Não publique sua chave nem capturas que a mostrem.
3. Em **Configurações → Bibliotecas → Avaliações adicionais · OMDb (opcional)**, cole a chave, salve e teste a conexão.
4. Clique em **Completar avaliações** para a biblioteca existente. Cada lote consulta até 100 títulos com ID do IMDb; repita para bibliotecas maiores. Os resultados são reutilizados por 30 dias. Novos títulos identificados consultam o OMDb automaticamente quando configurado.

Notas indisponíveis são omitidas. O conteúdo do OMDb tem licença CC BY-NC 4.0, independente da licença MIT do código.

## Ajuda, estatísticas e transparências

**F1 / ?** abre a ajuda sobre o vídeo; **Esc, F1, ? ou ×** fecham. **Ctrl+I** mostra estatísticas compactas com barras. Arraste o cabeçalho para mudar a posição; ela será lembrada.

Em **Configurações → Geral → Aparência**, ajuda, estatísticas e configurações durante a reprodução têm transparências independentes. A prévia é imediata; **Salvar e aplicar** mantém os valores. Fechar sem salvar restaura os anteriores. Na biblioteca, Configurações permanece opaca.

Capturas com um vídeo de teste gerado:

![Ajuda sobre o vídeo](images/player-help.png)
![Estatísticas de reprodução](images/player-statistics.png)

A reprodução continua entre episódios e filmes de uma saga, com uma recomendação ao terminar a saga. A contagem regressiva mostra a capa, permite cancelar e dura **10 segundos por padrão**, configurável entre 1 e 120 segundos. O relógio permite marcar ou remover o início dos créditos por título. A transmissão também respeita essa marca; a contagem aparece nos controles do Projektor, não sobre a TV.

O ícone de legendas ao lado do relógio abre a legenda externa selecionada no **Gaupol** ou em outro editor definido em **Legendas → Editor externo**. O Projektor recarrega alterações durante a reprodução local. Legendas embutidas precisam ser extraídas primeiro. Instalação opcional no Arch/CachyOS: `sudo pacman -S gaupol`.

Para inspecionar um MKV: **Ctrl+I → MKV · mkvinfo**. Requer MKVToolNix (`sudo pacman -S mkvtoolnix-cli` no Arch/CachyOS); sem a ferramenta, a opção fica oculta. O relatório permite rolar e copiar a saída normal do mkvinfo em inglês, sem examinar cada quadro. Não modifica o arquivo nem exige API.
