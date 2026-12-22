# Sources for a question

Open a meeting with a transcript, select a local Ollama model and enter a question with a distinctive word of at least four characters. Check a source and submit. The counts show candidate excerpts before evidence checks. A failed lookup leaves the meeting available. Saved answers and HTML exports can include excerpts and file names.

## Git

Install Git on PATH. Choose the root of a trusted repository in the native picker for each request. Search uses the indexed version of regular source and documentation files, including staged edits. Untracked files and unstaged changes are excluded. The adapter filters common sensitive names and lines and returns up to five hits. These filters can miss secrets. Only select repositories whose contents you can use with the local assistant.

## MCP

Set OPENVOXIS_MCP_PORT in the environment of the desktop process before launch. Use a trusted Streamable HTTP server at 127.0.0.1 on that port at /mcp. The client requests protocol 2025-06-18 and accepts search or memory_query with a query field and readOnlyHint set to true. It supports JSON and finite event streams with single-line JSON data. Up to four text results are considered.

The only tool argument is the first 500 characters of the typed question. Transcripts, prior messages and Git results stay out of the MCP request. The server controls logging, outbound access and actual tool behavior. The read-only annotation is a declaration by that server. Leave MCP disabled if unsure.
