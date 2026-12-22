# OpenVoxis · Guia rápido

Instale Git, Rust estável, Node.js 24, pnpm 11 e os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/). Na raiz, rode `pnpm install --frozen-lockfile` e depois `pnpm desktop`. Consulte o [README](../README.md) para configurar Python, Whisper multilíngue, identificação opcional de voz, FFmpeg e Ollama.

Selecione microfone e/ou sistema e clique em Gravar. Sem fontes selecionadas, o cronômetro funciona como simulador. Use o botão de marcação ou Control+Option+Command+M no Mac, Control+Alt+Shift+M no Windows. A captura de tela é manual. Os avisos experimentais do Teams dependem do título da janela e nunca iniciam a gravação sozinhos.

No histórico, abra os detalhes para ouvir as trilhas, navegar pelas falas, salvar notas e consultar o assistente. Para importar uma sessão antiga selecione o arquivo *_transcript.json com as notas, os metadados e as trilhas M4A ao lado. O processo cria uma cópia nova a cada importação. Não transfere o banco biométrico nem as conversas antigas.

O áudio permanece local até confirmação de exclusão. O primeiro processamento completo sugere revisão em 30 dias. Apagar imagens mantém o texto reconhecido. Excluir uma reunião não exclui os perfis globais de voz. Os dados locais não são criptografados pelo aplicativo. Os resultados de IA exigem revisão humana. Consulte a [matriz de cobertura](coverage.md).

## Fontes por pergunta

No assistente, marque Git para escolher a raiz de um repositório confiável. A busca lê a versão dos arquivos no índice. Os filtros podem deixar passar segredos. Para MCP, configure OPENVOXIS_MCP_PORT antes de iniciar o aplicativo e marque a opção de envio da pergunta. O servidor local recebe até 500 caracteres da pergunta e pode registrar ou encaminhar o conteúdo. Consulte os [detalhes de configuração](connectors.md). Citações e nomes de arquivos podem aparecer no histórico e no relatório exportado.

Se ativar a coleta automática durante a gravação, a primeira abertura da reunião com a transcrição final dispara uma revisão usando o modelo escolhido. O assistente mantém as edições e descarta duplicatas pela categoria e pela citação normalizada. Se a revisão falhar, você pode tentar de novo pelo botão de coleta ou desativar a revisão pendente. Confira as citações sinalizadas antes de compartilhar o relatório.
