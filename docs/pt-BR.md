# OpenVoxis · Guia rápido

Instale Git, Rust estável, Node.js 24, pnpm 11 e os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/). Na raiz, rode `pnpm install --frozen-lockfile` e depois `pnpm desktop`. Consulte o [README](../README.md) para configurar Python, Whisper multilíngue, identificação opcional de voz, FFmpeg e Ollama.

Selecione microfone e/ou sistema e clique em Gravar. Sem fontes selecionadas, o cronômetro funciona como simulador. Use o botão de marcação ou Control+Option+Command+M no Mac, Control+Alt+Shift+M no Windows. Os avisos experimentais do Teams usam indícios de uso do microfone e títulos de janelas e nunca iniciam a gravação sozinhos.

No histórico, abra os detalhes para ouvir as trilhas, navegar pelas falas, salvar notas e consultar o assistente. Para importar uma sessão antiga selecione o arquivo *_transcript.json com as notas, os metadados e as trilhas M4A ao lado. O processo cria uma cópia nova a cada importação. Não transfere o banco biométrico nem as conversas antigas.

O áudio permanece local até confirmação de exclusão. O primeiro processamento completo sugere revisão em 30 dias. Apagar imagens mantém o texto reconhecido. Excluir uma reunião não exclui os perfis globais de voz. Os dados locais não são criptografados pelo aplicativo. Os resultados de IA exigem revisão humana. Consulte a [matriz de cobertura](coverage.md).

## Captura durante a reunião

Se uma fonte de áudio falhar, confira o aviso no medidor. A outra continua gravando enquanto o aplicativo tenta reconectar. Sem nenhuma fonte funcional selecionada, a captura de áudio falha.

Em Telas, clique em Listar janelas visíveis, escolha uma janela e inicie as capturas. O aplicativo tenta salvar um PNG a cada cinco segundos após terminar o OCR anterior. Imagens consecutivas idênticas são descartadas. A janela inteira pode incluir conversas, notificações e outros conteúdos privados mesmo quando o compartilhamento termina. Clique em Parar capturas para interromper. Uma captura já iniciada pode terminar. A seleção vale só para a gravação em andamento. No Mac, conceda permissão de gravação de tela. No Windows, algumas janelas aceleradas ou protegidas podem retornar uma imagem vazia. Confira a primeira miniatura.

## Fontes por pergunta

No assistente, marque Git para escolher a raiz de um repositório confiável. A busca lê a versão dos arquivos no índice. Os filtros podem deixar passar segredos. Para MCP, configure OPENVOXIS_MCP_PORT antes de iniciar o aplicativo e marque a opção de envio da pergunta. O servidor local recebe até 500 caracteres da pergunta e pode registrar ou encaminhar o conteúdo. Consulte os [detalhes de configuração](connectors.md). Citações e nomes de arquivos podem aparecer no histórico e no relatório exportado.

Se ativar a coleta automática durante a gravação, a revisão em segundo plano começa depois da transcrição final com o modelo escolhido. O aplicativo precisa estar aberto. As revisões pendentes voltam na próxima inicialização. Autorizações antigas continuam com a revisão apenas ao abrir a reunião. O assistente mantém as edições e descarta duplicatas pela categoria e pela citação normalizada. Se a revisão falhar, você pode tentar de novo pelo botão de coleta ou desativar a revisão pendente. Confira as citações sinalizadas antes de compartilhar o relatório.

## Configuração de modelos e vozes

Em Diagnóstico local, abra Modelo de transcrição. Escolha uma pasta local confiável com o modelo convertido para faster-whisper ou baixe uma das opções multilíngues. O download acessa o Hugging Face e tenta abrir o modelo antes de salvar a preferência. A pasta escolhida tem prioridade sobre OPENVOXIS_MODEL. Voltar à configuração de ambiente preserva os modelos no disco. Para transcrever na CPU, instale uv e clique em Instalar e usar ambiente CPU. Essa etapa usa a rede. Para ativar a identificação de vozes, use Python externo com OPENVOXIS_PYTHON e os modelos opcionais.

Quando a identificação de voz estiver habilitada, transcrições novas podem incluir amostras no Banco de vozes. Use Ouvir para comparar os dois perfis antes de confirmar uma mesclagem. A reprodução usa até seis segundos da trilha original e pode incluir outras pessoas. A exclusão da trilha remove o acesso ao trecho. Os perfis de voz são armazenados separadamente.

## Telas de reuniões anteriores

Ao importar um arquivo terminado em _transcript.json, marque Incluir telas e OCR do Recorder para ler o arquivo _screen.jsonl e a pasta _screen ao lado dele. A linha do tempo mostra os eventos de compartilhamento, o apresentador quando informado e as descrições no instante da imagem. No Windows a conversão de HEIC depende do FFmpeg disponível. O texto é mantido mesmo sem a imagem.

Em Telas, informe um modelo visual instalado no Ollama local e clique em Descrever esta imagem localmente. A descrição é gerada sob demanda, pode conter erros e é preservada com o OCR mesmo depois de apagar as imagens. A análise de uma imagem nunca é necessária para continuar gravando o áudio.

## Ajustes de fala

Em Diagnóstico local, escolha separadamente o modelo final e o modelo ao vivo. Sem uma escolha específica, o modo ao vivo usa o modelo final. Uma preferência ilegível gera um aviso. Restaure o padrão para voltar a usar a configuração de ambiente.

Em Vozes, silêncio e eco, ajuste a pausa usada para dividir os trechos e a similaridade mínima exigida pelos dois modelos. Os padrões são 2 segundos e 0,55. O filtro textual remove frases simultâneas de cinco ou mais palavras iguais nos dois canais. Isso preserva o áudio original. O microfone selecionado pode ser trocado durante a gravação. Se o novo dispositivo não abrir, o aplicativo mantém a conexão anterior.


## Fila de transcrição

Pause a fila para concluir a reunião em processamento e adiar as seguintes. A pausa permanece após reiniciar. Retome pelo painel da fila. Depois de três tentativas, use Transcrever localmente nos detalhes da reunião. A fila de revisão do assistente é independente.

Em Diagnóstico local, CPU e memória incluem processos filhos. GPU mostra a utilização do dispositivo mais ocupado no Mac ou do motor mais ocupado no Windows, incluindo outros aplicativos. A falta de um contador aparece como indisponível. Em reuniões transcritas nesta versão, abra Tempo por etapa para consultar os tempos medidos no processamento final.

Em Vozes, silêncio e eco, ative Identificar vozes ao vivo para usar o banco local e os dois modelos de voz durante a reunião. A primeira versão da fala exibe o canal. A revisão pode exibir o nome conhecido ou um número provisório, como #1. Os números valem somente nessa gravação. O processamento final decide quais perfis serão persistidos. Na falta dos modelos, o texto ao vivo continua com os canais e um aviso.

## Detecção experimental de compartilhamento

Na gravação, selecione a janela da chamada e marque a opção do Teams antes de iniciar as capturas. O OpenVoxis consulta sinais de acessibilidade em português e inglês, como o controle de parar de compartilhar e o nome de quem está apresentando. O modo aguarda um sinal antes da primeira captura e registra transições na linha do tempo. No Mac, requer Acessibilidade e Gravação de Tela. Se o Teams ocultar os controles ou alterar os rótulos, pode haver falhas de detecção.

O aplicativo salva a janela selecionada inteira, inclusive conversas visíveis nela. Ao apresentar outra janela, o conteúdo pode não aparecer na janela da chamada. Verifique as miniaturas e interrompa antes de exibir algo sensível.

## Redução acústica de eco no Mac

Com o microfone padrão selecionado, ative a redução de eco antes da gravação. Ela usa o processamento de voz do macOS e pode reduzir o volume de outros aplicativos. Não permite escolher outro microfone durante a sessão. Se o processamento de voz falhar, confira o medidor. A trilha de sistema continua quando disponível. O filtro de frases duplicadas é independente dessa opção.

## Título e tags

Abra uma reunião transcrita e escolha Sugerir título e tags. Escolha Ollama, Unsloth ou um serviço compatível com OpenAI. Para Ollama, deixe o endereço em branco para usar o servidor do chat ou indique outro endereço local, como `http://127.0.0.1:11435`. Para os demais, inclua o caminho da API, por exemplo `http://127.0.0.1:8000/v1`. O aplicativo usa HTTP local em 127.0.0.1, inclusive quando você digita localhost. Para autenticar nos serviços compatíveis, defina OPENVOXIS_METADATA_ENDPOINT com o endereço completo usando 127.0.0.1 e OPENVOXIS_METADATA_KEY no ambiente antes de iniciar. A chave só segue para essa porta e caminho base. Sem esse endereço, a opção anterior OPENVOXIS_METADATA_PORT continua válida apenas para /v1. A listagem de modelos não envia a transcrição. Ao gerar, são enviados trechos do início, meio e fim. Confie no serviço antes de usá-lo. Aplique a sugestão ao rascunho, revise e clique em Salvar.

Para agrupar perfis, escolha no Banco de vozes o perfil que permanecerá, ajuste o nome, marque as outras vozes e confirme. O destino mantém os próprios vetores. Para cada reunião é mantido o trecho disponível mais longo. Ao ouvir uma voz aparecem até três opções de gravações diferentes, quando disponíveis. O agrupamento atualiza os rótulos históricos e não tem desfazer.

A revisão preserva itens confirmados, resolvidos, descartados ou editados por você. Se a mesma ação aparecer na transcrição final com uma citação corrigida, o rascunho sem edição pode ir para Descartados e substituídos. Nessa seção, use Restaurar para recuperar o item. O relatório HTML deixa de fora os itens arquivados.

A lista de áudios vencidos é reavaliada ao abrir a biblioteca e a cada hora. Ela independe da busca. Escolha manter, adiar ou confirmar a remoção das trilhas de cada reunião. A limpeza fica bloqueada se houver transcrição pendente, trilhas sem texto, revisão automática ainda pendente ou dados de revisão inválidos. A exclusão manual nos detalhes é uma ação distinta.

Quando os avisos do Teams estão ativos, uma chamada detectada também exibe um painel flutuante. Sem uma fonte selecionada, abra o aplicativo pelo painel e escolha o áudio. O aplicativo confere o estado da chamada novamente antes de executar a ação confirmada. Se o painel não funcionar no seu gerenciador de janelas, o aviso permanece na janela principal.

### Notas e documentos de apoio

Em Detalhes e anotações, selecione o texto para aplicar negrito ou itálico. Os comandos de lista, tarefa e título de seção atuam sobre linhas. Marque as tarefas na prévia e use Salvar. As notas continuam em texto simples com marcadores.

No assistente, selecione documentos locais e marque a opção de usá-los na coleta para incluir até três trechos relevantes por bloco no contexto do modelo local. Essa opção também vale para a coleta automática aberta. Desmarque para interromper o uso nas próximas solicitações. Os arquivos selecionados não são reabertos na revisão em segundo plano após reiniciar. Confira as sugestões com a fala citada antes de confirmar.

### Gravar sem transcrição automática

Selecione o microfone ou o áudio do sistema e marque **Gravar sem transcrição automática** antes de iniciar. A preferência fica salva. Novas gravações deixam de iniciar o texto ao vivo e de entrar na fila de transcrição, inclusive após recuperação de uma interrupção. Para processar depois, abra os detalhes e escolha **Transcrever localmente**. Isso não cancela tarefas anteriores nem altera as opções de captura de tela.

No macOS, fechar a janela em tela cheia sai da tela cheia. Fora dela, fechar oculta a janela e mantém a gravação. Clique no Dock para reabrir. Para encerrar o aplicativo, use ⌘Q. No Windows, fechar durante a captura minimiza a janela.

### Preparar, acompanhar e encerrar

Selecione uma fonte de áudio e abra **Preparar reunião**. Preencha um assunto por linha, glossário e duração em minutos. Para coleta automática, ative o texto ao vivo, marque a opção do Ollama e informe um modelo local instalado. A gravação continua sem o assistente se o modelo estiver ausente. A seleção vale para a reunião atual. Nos últimos cinco minutos, o painel sinaliza assuntos e itens em aberto. A duração não interrompe a gravação. Marque os assuntos tratados, filtre pendências e escolha se deseja abrir o relatório HTML depois de salvar.

Na linha do tempo, escolha até 1, 3, 6 ou 10 falas por bloco. Uma nova pessoa, pausa superior a 20 segundos, bloco com mais de 90 segundos, tela ou nota divide o bloco. A busca conserva o contexto da fala encontrada. Cada frase mantém seu próprio botão de reprodução.

A transcrição final indica a etapa e, quando disponível, a posição do último trecho por trilha. Interromper uma transcrição da fila pausa a fila e devolve a tentativa. Um arquivo de preferência do Whisper inválido suspende o processamento automático de novas gravações. Confira o caminho indicado, escolha outro modelo em Diagnóstico local e tente novamente. O modo manual conserva as trilhas para processamento posterior.

### Recorte e leitura visual

Antes de iniciar as capturas periódicas, ajuste as quatro bordas em porcentagem da janela. A caixa representa a área que será mantida. A janela inteira é capturada em memória e apenas a região selecionada é gravada em PNG e entregue ao OCR. Se a janela mudar de tamanho ou o conteúdo se deslocar, confira novamente o enquadramento. O recorte não garante anonimização.

A descrição automática opcional usa um modelo visual local do Ollama. Ela considera apenas imagens novas, com pouco texto, termos de gráficos ou várias porcentagens. Enquanto uma descrição está em andamento, outras capturas continuam, sem acumular pedidos. Uma falha suspende novas descrições automáticas até reiniciar as capturas. É possível solicitar uma descrição manual depois.

Em Diagnóstico local, o ajuste opcional de maiúsculas e minúsculas considera o glossário e siglas ou nomes com capitalização interna reconhecidos nos 90 segundos anteriores. A opção só altera a grafia de palavras já transcritas.

### Revisões e diagnóstico

O texto ao vivo usa trechos de pelo menos 3,5 segundos e uma janela de até 17,5 segundos. A mesma fala pode receber um nome ou correção posterior. O assistente procura manter as edições manuais quando a citação muda. As identificações ao vivo são provisórias.

Se uma trilha contiver fala sem idioma confiável, a transcrição anterior permanece. Em Detalhes e anotações, selecione o idioma desta tentativa e transcreva novamente. Isso não muda o padrão da reunião. Em Diagnóstico local, o atraso de cada canal representa o áudio acumulado entre a leitura da janela e o fim do processamento. O traço indica uma medição indisponível.

Para nomear uma voz identificada, use **Nomear locutor** ao lado da fala. Salvar altera o nome do perfil em todas as reuniões. Rótulos de canal como mic e system não são perfis de voz.

### Alterar as fontes na gravação

Se começou com uma única fonte, use **Adicionar áudio do sistema** ou **Adicionar microfone padrão**. O início da segunda trilha recebe silêncio até o primeiro bloco capturado para preservar os horários. É possível silenciar e reativar cada trilha. O dispositivo pode continuar aberto enquanto a trilha está silenciada.

A opção de poupar a transcrição de cópias fica desligada por padrão. Quando ligada, compara o áudio do microfone com um intervalo do sistema já transcrito. Só evita o processamento ao vivo se os sinais coincidirem após ajuste de volume. Na dúvida, processa os dois. A gravação original e a transcrição final continuam usando ambas as trilhas. Essa opção é independente da redução de eco do macOS e da remoção de frases duplicadas.

## Migrar ajustes do Recorder

Em Diagnóstico local, abra Importar ajustes do Recorder e selecione o arquivo config.json. Confira os valores antes de aplicar. O OpenVoxis ignora credenciais, caminhos, servidores, modelos, dispositivos específicos, captura de tela e regras de exclusão. Os limiares de fala e de identificação podem precisar de ajustes porque os modelos são diferentes. Para usar a redução de eco do macOS, escolha o microfone padrão.

### Biblioteca e encerramento

Use Atualizar biblioteca para reler as reuniões sem iniciar uma transcrição. A busca também aceita o identificador da reunião. As contagens de favoritas, notas e tags consideram a biblioteca inteira, sem a gravação em andamento. Separe tags por vírgula e clique no × para remover uma delas. Salvar consolida grafias que só diferem por maiúsculas e minúsculas. Os rascunhos sobrevivem à filtragem enquanto a biblioteca estiver aberta. Clique em Salvar antes de sair.

Abrir áudio usa o aplicativo padrão do sistema. Mostrar arquivo localiza a trilha. Também é possível abrir a pasta da reunião ou a biblioteca.

Durante a reunião, abra Pendências antes de encerrar para conferir tópicos ainda não tratados e itens em aberto com seus responsáveis. Quando há duração planejada e pendências, o painel abre nos últimos cinco minutos. Marcar um tópico como tratado atualiza a pauta. Para desfazer, use Assuntos tratados no assistente.

### Notas individuais e prazos personalizados

Em Detalhes e anotações, abra Lista de notas. Cada linha com texto permite copiar, selecionar para edição e remover. A última remoção pode ser desfeita antes de outra edição. Use Salvar para gravar as mudanças. Se houver áudio e a linha começar com um horário entre colchetes, Ouvir trecho inicia a reprodução nesse instante.

Use Outro prazo, informe de 1 a 3.650 dias e clique em Aplicar prazo. Antes da gravação, a contagem começa com a primeira transcrição local completa. Ao alterar o prazo de uma reunião existente, a contagem começa na alteração. A escolha de zero dias permite revisar a remoção imediatamente quando o áudio estiver elegível. A exclusão por prazo exige confirmação.

Novas importações do Recorder preservam a preferência por reunião, inclusive Nunca apagar. Um prazo desconhecido mantém o áudio sem vencimento. A importação registra as trilhas copiadas e mantém o áudio protegido até uma transcrição local completa dessas trilhas. Os arquivos originais e as reuniões já importadas permanecem como estavam.

Consulte a [auditoria funcional](auditoria-funcional.md) para conferir os testes, limites e resultados por categoria.

### Revisar mídia vencida

Confira as reuniões, as quantidades de faixas e imagens e o espaço ocupado antes de confirmar. Você pode adiar por 30 dias, guardar sem prazo, decidir depois ou excluir permanentemente os áudios e as telas da lista. A exclusão mantém as notas, a transcrição e o texto extraído das telas. Se a lista mudar antes da confirmação, revise novamente. Em caso de erro de disco, confira a lista atualizada. Arquivos já excluídos não são restaurados.

### Preparar e localizar reuniões

Em Diagnóstico local, salve um termo por linha no glossário padrão. Para apagar o padrão, salve o campo vazio. A personalização de uma reunião vale só para ela. O padrão fica no dispositivo e não altera o histórico.
Na biblioteca, combine tags e locutores com busca, favoritos e notas. A contagem por locutor inclui nomes importados e considera cada reunião uma vez. Filtros de tags e locutores que desaparecerem do histórico são removidos.
