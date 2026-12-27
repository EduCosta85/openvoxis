# Sources for a question

Open a meeting with a transcript, select a local Ollama model and enter a question with a distinctive word of at least four characters. Check a source and submit. The counts show candidate excerpts before evidence checks. A failed lookup leaves the meeting available. The local model sees up to four recent replies for context. Prior chat alone cannot support a citation. Answers can cite notes, the agenda, glossary, assistant items, OCR and figure descriptions separately from speech. Saved answers and HTML exports can include excerpts and file names.

## Git

Install Git on PATH. Choose the root of a trusted repository in the native picker for each request. Search uses the indexed version of regular source and documentation files, including staged edits. Untracked files and unstaged changes are excluded. The adapter filters common sensitive names and lines and returns up to five hits. These filters can miss secrets. Only select repositories whose contents you can use with the local assistant.

## MCP

Set OPENVOXIS_MCP_PORT in the environment of the desktop process before launch. Use a trusted Streamable HTTP server at 127.0.0.1 on that port at /mcp. The client requests protocol 2025-06-18 and accepts search or memory_query with a query field and readOnlyHint set to true. It supports JSON and finite event streams with single-line JSON data. Up to four text results are considered.

The only tool argument is the first 500 characters of the typed question. Transcripts, prior messages and Git results stay out of the MCP request. The server controls logging, outbound access and actual tool behavior. The read-only annotation is a declaration by that server. Leave MCP disabled if unsure.

## Cards, documents and events

Configure OPENVOXIS_MCP_STDIO as a JSON array containing an absolute path to a trusted local MCP executable followed by its fixed arguments. Example on macOS: `["/opt/homebrew/bin/example-mcp", "serve"]`. Only the process environment can select the executable. Use an actual installed server in place of the example. The client passes a limited environment with system paths and home directory information. Your server may have its own credentials or network access.

Select categories per question. The server must speak newline-delimited MCP JSON-RPC over standard input and output. Supported read-only names are search_cards or cards_search, search_documents, search_docs or documents_search, and search_events or events_search. Each tool must advertise readOnlyHint and accept a query string with no additional required arguments. Up to one lookup is made per selected category. Only the first 500 characters of the question are sent to these tools. Unavailable categories are reported individually.

External excerpts from all enabled sources are ranked locally by matching question terms. At most eight distinct excerpts go to the model alongside the meeting. A result is displayed only when supported by a literal quote from the corresponding excerpt. The quote check does not establish that the model's interpretation is correct.

## Preparing meeting context

Choose an agenda line or enter a topic in Prepare context from the agenda. Edit lookup copies one topic into the editable field. Prepare context lookup on a suggestion does the same for the item text. Look up once sends only that field (up to 500 characters). Alternatively check up to eight agenda topics and select Look up checked topics. Each distinct selected line goes to the same chosen source in order. Duplicate excerpts are collapsed. The batch shares the five-minute job deadline and can be stopped. The lookup request omits speech, notes, screenshots and other agenda lines. No text model is required to preview the results.

Adding an excerpt makes it available to chat in the current meeting, except for knowledge sections which are restricted to collection. Dismissing a result removes the preview. Remove an added section separately to stop using it. Enable document context separately for local collection. Adding more results turns that setting off so you can review the selection. The automatic collector never initiates a connector lookup. The local model can incorporate terminology from selected excerpts in saved suggestions. Check both the generated text and its cited speech.

## Section index adapter

To integrate a trusted local knowledge service, set OPENVOXIS_SECTIONS_PORT to its local port. Under Prepare context from the agenda, choose Local knowledge sections and review the lookup text. The source indicator checks configuration only. An explicit lookup posts to `http://127.0.0.1:<port>/v1/sections/search`. The service should accept JSON of the form `{"query":"deployment policy","limit":8}` and return `{"sections":[{"title":"Release process","text":"Review the change log."}]}`. No link is required. The client ignores unrelated fields, rejects redirects and reads at most 512001 bytes to enforce a 512000-byte response limit. A local service can forward queries or log them. Use only trusted services.

## Meeting cards

Prepare up to 12 cards before recording or add them in Assistant and chat. A card contains a title and plain text. No link is needed. Save a lookup result explicitly to persist it in the local meeting database. Simply looking up a topic never saves the returned cards. A saved card remains available after closing the window and during background review. Turn on collection only to exclude the card from chat. Knowledge section results always have this restriction.

The local model gets up to three cards per request, ranked by overlap with the question or the current discussion. Collection treats cards as terminology and requires quotes from speech. Chat can cite an eligible card directly. Dismissal excludes a card from future prompts without changing prior suggestions or answers. Restore it or remove it permanently from the meeting. Meeting exports omit the card list, but can include quotes already used in chat.
