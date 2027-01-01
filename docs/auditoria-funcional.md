# Auditoria funcional do OpenVoxis

Escopo de 28 casos de uso do Recorder para a prévia de macOS e Windows. O relatório separa presença da função, evidência de teste e limites de validação. Uma linha com teste sintético cobre o cenário descrito, sem certificar todos os ambientes. Linux está fora desta rodada.

## Como interpretar a matriz

Os nomes dos módulos remetem à [interface](../apps/desktop/src/features/recording), ao [aplicativo nativo](../apps/desktop/src-tauri/src), à [captura](../crates/platform/src), ao [armazenamento](../crates/storage/src/lib.rs) e aos [processadores](../workers). Os testes de interface em [desktop-smoke.cjs](../tests/desktop-smoke.cjs) usam uma ponte simulada. Os testes de [reprodução nativa](../tests/native_playback.py) e [inicialização do pacote](../tests/preview_startup.py) usam executáveis reais com perfis separados. Testes de modelo usam material sintético.

| Caso | Operação verificada e referência | Evidência e limite |
|---|---|---|
| A01 | Início, níveis, silenciar, adicionar segunda fonte, parar e recuperar. Simulator, main.rs, capture.rs | O teste motor_failure recupera duração, fecha compartilhamento e preserva a fila. O cenário --motor simula queda e nova tentativa. |
| A02 | Entrada padrão ou persistida, atualização ao foco, troca, reconexão e saída de 48 kHz. Simulator e capture.rs | two_hour_device_clock_and_rate_switches cobre desvios e trocas simuladas de taxa. Falta troca física Bluetooth durante uma chamada. |
| A03 | Processamento acústico opcional no Mac, descarte de cópia e eco textual independentes. voice.m, live.py e echo.py | test_audio.py exercita sobreposição e evidência insuficiente. Medir o efeito acústico de alto-falantes e microfones reais. |
| A04 | Sinais do Teams, painel sem foco, dispensa e nova verificação antes da ação. CallPrompt e meeting.rs | --teams cobre sinal obsoleto, dispensa durante a verificação e parada manual. Validar foco e propriedade do microfone em chamadas reais. |
| A05 | Fechar, ocultar, restaurar e sair. Recuperar gravações marcadas e limitar tentativas. main.rs e storage | queue_attempts_and_cascade, testes de encerramento em jobs.rs e preview_startup.py. No Windows a janela pode minimizar. Falta testar queda física de energia. |
| T01 | Processo ao vivo, avanço de 3,5 s e janela máxima de 17,5 s por trilha. live.py, live.rs e reconcile.ts | test_transcription.py e timeline.test.mjs cobrem segunda trilha, identificação tardia, remoções e edições preservadas. Latência depende da máquina. |
| T02 | Modelo ao vivo separado, idioma fixo ou votação final por trilha. transcribe.py | test_vote_samples_no_more_than_twelve_windows_per_track verifica início mudo, até 12 janelas de 30 s e confiança mínima de 50%. Detecção simulada nesse teste. |
| T03 | Filtragem, vozes, eco, ordenação, aviso de cobertura e publicação transacional. transcribe.py, Metrics e storage | test_audio.py, test_transcription.py e testes de publicação. Áudio parcial fica protegido. Avaliar precisão em fala espontânea. |
| T04 | Seleção múltipla, M4A ou WAV, fuso, data pelo nome, contêiner ou arquivo, progresso e cancelamento. media.rs | date_formats_use_user_zone, compact_import_preview e desktop-smoke. FFmpeg e ffprobe dependem da instalação. |
| V01 | Duas representações de voz, limiar, margem de ambiguidade e reconhecimento entre sessões. speakers/identify.py | test_voices.py e voice_replay.py. Vozes sintéticas não estabelecem taxa de identificação de pessoas reais. |
| V02 | Nomeação, agrupamento com destino, atualização histórica e até três trechos. Voices, preview.rs e storage | voice_group_merges_atomically e desktop-smoke. A reprodução requer a mídia original. |
| B01 | Nomes importados, remoção de filtros obsoletos. Filtros combinados, contagens, identificador, nomes, tags, favoritos, pastas e rascunhos. Simulator | desktop-smoke preserva alterações ao filtrar e atualizar. Rascunhos em memória precisam ser salvos antes de fechar. |
| B02 | Título e tags com aplicação ou descarte, listagem e endereço por serviço. Metadata e metadata.py | test_metadata.py verifica vínculo da chave à porta e ao caminho. Apenas servidores locais, chave pelo ambiente. |
| B03 | Reprodução conjunta, busca, grupos, destaque, salto, copiar, abrir e revelar. Simulator e timeline.ts | native_playback verifica WAV, M4A, pausa e salto além da trilha curta. Reuniões sem áudio mantêm o texto. |
| B04 | Notas ao vivo ou por fala, marca independente, formatação, navegação, edição, remoção e desfazer. NoteTools e meeting.rs | timeline.test.mjs, desktop-smoke e live_notes_preserve_independent_marks. Cada linha não vazia é uma entrada. |
| B05 | Remoção seletiva e total. media.rs e storage | deleting_tracks_retains_text_and_identity verifica referências por canal, fila, transcrição e perfis. Excluir reunião remove anexos e referências locais. O perfil global permanece. |
| S01 | Captura autorizada por janela, sinais do apresentador, cadência de 5 s, deduplicação, OCR e figuras. Screens e screen.rs | Testes de transição, repetição, recorte e OCR. HEIC no Mac e PNG no Windows. Falta validar apresentação recebida de terceiro no Teams. |
| S02 | Grafia por termos visuais, início e fim, miniatura, ampliação e texto após remoção. screen.rs e timeline.ts | screen_terms_never_invent_speech, legacy_timeline e retry_preserves_timing. A qualidade de OCR varia por tela. |
| I01 | Preferência padrão, controle por reunião, pauta, cartões, duração, glossário padrão local e por reunião e marca global. Assistant e meeting.rs | plan_requires_consent e desktop-smoke verificam preparação, falha e retomada. Atalho depende de disponibilidade no sistema. |
| I02 | Coleta de 30 a 90 s, atraso até 180 s, cinco tipos de item, revisão por evidência e proteção de edições. collection.ts e reconcile.ts | timeline.test.mjs e test_explicit.py. A avaliação independente abaixo encontrou omissões e classificações incorretas. |
| I03 | Navegação, edição, resolução, descarte, contexto, encerramento, revisão em blocos de 12 mil caracteres e HTML. Assistant | test_assistant.py, reports_escape_untrusted_meetings e desktop-smoke. Revisar decisões antes de compartilhar. |
| I04 | Memória HTTP, ferramentas stdio, documentos, seções e cartões exclusivos de coleta. connectors/search.py | test_connectors.py e desktop-smoke cobrem escopo e falhas parciais. Serviços reais dependem de configuração e acesso. |
| I05 | Perguntas antes e depois de haver fala, fontes, histórico, Git, cancelamento e limpeza. Assistant, local.py e jobs.rs | BeforeSpeech, MeetingFields e native_playback. Até oito trechos externos classificados e cinco minutos por trabalho do assistente. A busca usa as fontes escolhidas. |
| I06 | Reprodução com velocidade, revisão final, exclusão de descartes e pontuação por categoria. replay.py e benchmark.py | test_replay.py cobre correspondência única, tempo e termos comuns. Pontuação lexical não mede equivalência semântica. |
| D01 | Revisão padrão de 30 dias, nunca, imediata ou personalizada, lista na abertura e por hora, adiamento e proteção. Retention e media.rs | Testes de prazo, migração, fila e revisão. Revisão em lote com nova verificação de arquivos e prazos. Exclusão de áudio e telas exige confirmação. Reimportar não apaga os originais. |
| D02 | Preferência ausente ou inválida, motivo, recuperação manual e fuso do sistema. models.rs e Simulator | --broken verifica duas trilhas sem transcrição automática e recuperação do fuso sem sobrescrever a preferência antes da escolha. |
| D03 | Fuso, idioma, silêncio, vozes, grupos, eco, tela, diagnóstico e instalação de modelo. SpeechSettings e ModelSettings | managed_runtime_smoke, test_transcription.py e desktop-smoke. Instalação do modelo exige acesso externo. Validar permissões numa máquina nova. |
| D04 | CPU, memória, GPU, fila, processos e tempos por etapa. Metrics, gpu.rs e live.rs | Testes de GPU distinguem leitura ausente de zero. Contadores físicos do Windows ainda precisam de validação. |

## Avaliação das sugestões

Use o modelo local qwen2.5:0.5b com o servidor Ollama. Este comando produz métricas globais e por categoria sem imprimir as falas.

```sh
python -m workers.assistant.benchmark tests/fixtures/functional-audit.json --model qwen2.5:0.5b --by-kind
```

O conjunto de desenvolvimento inclui bilingual.json, mixed-turns.json e agreements.json. A revisão combinada recuperou 56 de 56 referências sem sugestões extras. Esses exemplos orientaram ajustes.

A primeira execução de [functional-audit.json](../tests/fixtures/functional-audit.json) ocorreu depois dos ajustes. São oito reuniões sintéticas, incluindo duas sem eventos esperados. A avaliação combinada de fala ao vivo e revisão gerou 23 sugestões, com 20 acertos entre 24 referências. Precisão de 87,0% e cobertura de 83,3%. Essa amostra é pequena e passa a ser pública para futuras regressões. Em novas avaliações independentes, use casos inéditos.

| Categoria | Esperados | Sugeridos | Acertos |
|---|---:|---:|---:|
| Assunto | 4 | 6 | 4 |
| Pergunta | 5 | 5 | 5 |
| Esclarecimento | 5 | 5 | 4 |
| Tarefa | 5 | 4 | 4 |
| Decisão | 5 | 3 | 3 |

## Critérios para sair da prévia

Repetir as verificações manuais de [cobertura](coverage.md) com consentimento. Priorizar uma apresentação remota do Teams, transições de dispositivos físicos, gravação e GPU em Windows, arquivos legados representativos e reuniões espontâneas rotuladas. Distribuição assinada depende de credenciais dos responsáveis pela publicação.

## Reavaliação com pausas, migração e compartilhamento

### Sugestões e horários

Na primeira execução de [follow-up.json](../tests/fixtures/follow-up.json), dez reuniões sintéticas em inglês e português produziram 31 sugestões, com 27 acertos entre 33 eventos. A precisão foi 87,1% e a cobertura foi 81,8%. Algumas citações abrangiam duas frases e ocultavam o evento da primeira. O processador agora separa evidências por frase quando há mais de uma correspondência e recupera afirmações explícitas.

Após os ajustes, os cinco conjuntos de regressão somaram 113 acertos em 113 eventos, sem resultados extras na revisão combinada. Os exemplos participaram do desenvolvimento. A precisão em conversas espontâneas permanece em aberto.

O [teste de áudio](../tests/audio_events.py) gera duas gravações temporárias com vozes do macOS. Compara a avaliação do texto de referência com a avaliação da transcrição real, com tolerância de seis segundos. As dez sugestões apareciam inicialmente, mas só seis estavam dentro da tolerância. A separação por pausas nos horários das palavras recuperou as dez. Alinhamentos incompletos preservam o texto original. Em um teste separado de 22 minutos e meio, quatro falas entre janelas silenciosas foram recuperadas com idioma automático. A votação continua limitada a doze chamadas de detecção por trilha.

Para reproduzir no Mac, instale as dependências CPU, FFmpeg, as vozes Luciana e Samantha, um modelo multilíngue local e o modelo indicado no Ollama local. Execute na raiz, substituindo o caminho do Whisper.

```sh
python tests/audio_events.py --whisper /caminho/whisper-base --model qwen2.5:0.5b
python -m workers.assistant.benchmark tests/fixtures/follow-up.json --model qwen2.5:0.5b --by-kind
```

### Importação e capturas

O teste `cargo test -p openvoxis --locked legacy_dual_track_archive_round_trip -- --ignored` usa FFmpeg com AAC para criar duas trilhas e importa notas, tags, data, favorito, transcrição, prazo e uma descrição de figura. Depois da exclusão das cópias, verifica os originais byte a byte. O teste de caminhos usa uma imagem PNG sintética. A leitura aceita separadores do Windows e do macOS e só procura imagens na pasta da reunião. Na ausência de um horário de tela válido, a figura usa o horário do próprio evento.

Quando a opção de capturar somente durante o compartilhamento está ativa, o aplicativo confere o sinal antes e depois da leitura da janela. Descarta a imagem temporária se o sinal mudar. O teste [share-region.m](../tests/share-region.m) usa uma árvore sintética de acessibilidade e cobre títulos ambíguos, rótulos em dois idiomas e coordenadas negativas. O teste [share-region.ps1](../tests/share-region.ps1) exercita o caminho de seleção do Windows. Uma reunião real ainda é necessária para verificar como a versão instalada do Teams expõe esses sinais.
