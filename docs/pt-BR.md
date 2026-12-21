# OpenVoxis · Guia rápido

Instale Git, Rust estável, Node.js 24, pnpm 11 e os [pré-requisitos do Tauri](https://v2.tauri.app/start/prerequisites/). Na raiz do projeto, rode `pnpm install --frozen-lockfile` e depois `pnpm desktop`.

Escolha Português, inicie uma simulação e encerre pelo botão. Abra o app novamente e confira a duração no histórico. Para testar a recuperação, saia do aplicativo durante outra simulação e abra novamente. A segunda sessão deve aparecer como interrompida.

Para gravar, marque microfone, áudio do sistema ou ambos. Sem seleção, o app mantém o modo de simulação. Em Detalhes, ouça cada faixa, edite título, notas e tags ou marque como favorita. A busca inclui a transcrição.

As gravações permanecem no computador até a remoção manual. A captura ainda é experimental. Confira as permissões e teste os dispositivos antes de usar em reunião. A transcrição opcional exige o modelo local e as duas variáveis descritas no [README](../README.md).
