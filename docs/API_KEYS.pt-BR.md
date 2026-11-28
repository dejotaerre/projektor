# Configurar os serviços, passo a passo

[English](API_KEYS.md) · [Español](API_KEYS.es.md) · [Voltar](README.pt-BR.md)


![Abra Configurações → Bibliotecas para inserir as chaves.](images/api-settings.png)

Uma chave de API é uma credencial para o Projektor consultar um serviço. Você a obtém no site do provedor e cola na aplicação uma vez. **Não precisa programar. As chaves não são obrigatórias para reproduzir arquivos locais.**

Não publique chaves em issues, chats ou capturas. Se uma chave for exposta, gere outra no provedor e substitua no Projektor.


Comece pelo **TMDB**, teste a conexão e depois configure o OpenSubtitles. São dois serviços com duas chaves diferentes. Abra a **engrenagem no topo → Bibliotecas**. Role para baixo se não encontrar Legendas automáticas.

A captura está em inglês; sua interface segue o idioma escolhido:

| Na captura | Em português |
| --- | --- |
| Libraries | Bibliotecas |
| Online metadata | Metadados na Internet |
| Automatic subtitles | Legendas automáticas |
| Save key | Salvar chave |
| Test connection | Testar conexão |

Existem dois pares de botões: use **Salvar chave / Testar conexão** logo abaixo da chave que você colou. Aguarde a confirmação da conexão. Depois pode fechar Configurações: essas chaves não precisam do botão Salvar e aplicar da página Geral.


## TMDB: informações e capas

1. Entre no [The Movie Database](https://www.themoviedb.org/) e crie uma conta ou faça login. É **TMDB, não IMDb**; este processo não exige uma conta da Amazon.
2. Abra as [configurações de API](https://www.themoviedb.org/settings/api). Procure **Create/Criar** ou o link para solicitar uma chave. Os nomes podem mudar.
3. Leia as opções e os termos. Para sua biblioteca pessoal não comercial, escolha a opção que descreve esse uso. Um serviço comercial deve seguir as condições comerciais, sem declarar um uso pessoal incorreto.
4. Se houver formulário, use dados verdadeiros. Nome: **Projektor — biblioteca pessoal**; URL: `https://github.com/dejotaerre/projektor`; tipo: **Desktop Application**. Descrição: “Biblioteca pessoal de mídia para identificar filmes e séries locais e exibir metadados e capas”. Informe dados de contato somente ao provedor, nunca ao repositório. Não invente dados.
5. Na página de credenciais, copie a **API key** ou o **API Read Access Token**. Projektor aceita ambos. Remova espaços no início e no fim.
6. Em **Configurações → Bibliotecas → Metadados na Internet**, cole, clique em **Salvar chave** e depois em **Testar conexão**. O campo pode ficar vazio após salvar; isso não significa que a chave foi perdida.
7. Após a confirmação, use **⋮ → Buscar ou corrigir identificação** em um filme. Confira título, ano e sinopse antes de confirmar. Novos títulos podem ser identificados automaticamente quando a correspondência é clara.

O TMDB documenta uso gratuito não comercial com atribuição; o uso comercial tem outras condições. Consulte o [FAQ oficial](https://developer.themoviedb.org/docs/faq). Este guia não garante preços permanentes nem substitui as políticas de privacidade do provedor.

## OpenSubtitles.com: legendas automáticas

1. Entre no [OpenSubtitles.com](https://www.opensubtitles.com/) e crie uma conta ou faça login. Usamos **.com**, não a antiga API `.org`.
2. No perfil, procure [**API Consumers**](https://www.opensubtitles.com/en/consumers). Se o menu mudou, consulte o [guia oficial](https://opensubtitles.tawk.help/article/getting-started).
3. Crie um consumidor para sua instalação pessoal do Projektor. Se solicitado, informe a URL do projeto e descreva o download de legendas correspondentes à sua biblioteca local. Leia os termos e limites antes de aceitar ou contratar algo.
4. Copie a **API key** gerada. A senha do site não é uma chave API; Projektor não solicita essa senha.
5. Em **Configurações → Bibliotecas → Legendas automáticas**, cole a chave, clique em **Salvar chave** e em **Testar conexão**.
6. Abra Projektor uma vez para instalar o serviço e mantenha **Verificar em segundo plano** ativado em Configurações → Bibliotecas. Depois pode fechar a janela enquanto novos arquivos são detectados. Atualmente, o download automático procura **legendas em espanhol com correspondência exata**, preserva as existentes e pode salvar um arquivo ao lado do vídeo. A pasta precisa permitir gravação.

Uma conexão verificada não garante legenda disponível ou cota de download. Não contrate um plano apenas porque este guia menciona a API; consulte as exigências atuais do provedor.

## Se houver problemas

- **Chave inválida:** copie a credencial correta, remova espaços e salve antes de testar.
- **Falha na conexão:** confira a Internet e a mensagem do serviço.
- **Cota esgotada:** aguarde, em vez de repetir solicitações.
- **Filme incorreto:** tente o título original ou em inglês e o ano; corrija manualmente.
- **Sem download de legenda:** pode já existir uma, não haver correspondência exata em espanhol, faltar cota ou permissão de gravação.

Você pode começar sem chaves: adicionar pastas, verificar e reproduzir com suas legendas existentes. Configure os serviços depois, sem reinstalar.
