# Projektor · Dejotaerre

**Biblioteca de mídia local, reprodutor nativo para Linux e transmissão para Google Cast. Sem precisar do Jellyfin.**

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

No Arch Linux / CachyOS:

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv clang pkgconf python python-pychromecast ffmpeg git
git clone https://github.com/dejotaerre/projektor.git
cd projektor
cargo build --locked --release
python3 scripts/install.py
```

Requer Rust 1.92+, GTK4 4.12+ e libadwaita 1.6+. Outras distribuições precisam das dependências equivalentes e ainda não foram validadas. O instalador usa apenas as pastas do seu usuário, sem sudo.

1. Abra Projektor pelo menu do desktop.
2. Em Configurações → Bibliotecas, adicione suas pastas e faça a verificação. Compartilhamentos NAS precisam estar montados antes.
3. Configure os serviços opcionais com o [guia de chaves](API_KEYS.pt-BR.md).
4. Abra um filme ou use o ícone de transmissão.

A biblioteca começa vazia. Filmes, capas, credenciais e histórico não são incluídos. As capturas mostram uma biblioteca de desenvolvimento. Coleções existentes podem ser exibidas, mas esta versão não tem um assistente de migração do Jellyfin nem cria automaticamente sagas em uma biblioteca nova.

![Configurações](images/settings.png)

## Reprodução e TV

Espaço/clique simples: pausar; F/F11/clique duplo: tela cheia; esquerda/direita: ±10 s; com Shift: ±30 s; cima/baixo: volume; M: silenciar; A/S: áudio/legendas; Escape: voltar.

O serviço de transmissão continua quando a janela é fechada. Abra novamente para controlar a sessão. A reprodução automática segue coleções ordenadas, episódios ou recomendações da sua biblioteca. O PC deve continuar ligado e o NAS acessível. Encerrar a sessão ou desligar o PC pode interromper a reprodução. A transmissão usa HTTP temporário na rede local, porta 8765; nem todo TV box suporta Google Cast.

## Dados e licença

As chaves ficam em arquivos locais com permissões restritas, sem criptografia. Não publique configurações ou logs sem revisão. O monitoramento da biblioteca funciona enquanto a aplicação está aberta. Downloads de legendas podem criar arquivos ao lado do vídeo quando há permissão; legendas existentes são preservadas. Algumas transmissões precisam de espaço temporário.

Consulte os [detalhes e limitações](../README.md). Código original sob [MIT](../LICENSE); dependências e imagens mantêm suas licenças: [avisos](../THIRD_PARTY.md). Projektor não fornece filmes nem concede direitos sobre eles.

This product uses the TMDB API but is not endorsed or certified by TMDB.
