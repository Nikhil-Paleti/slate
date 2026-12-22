-- Which agent made each time entry, through a tool call over MCP: the
-- token or app it used. NULL for his own entries, made in the web app or
-- with the CLI. The server sets it, as a field devices sync but never
-- write, the first time an MCP write gives the entry its task. Reports
-- use it to show his own time apart from agents' time.
--
-- Entries made before now stay NULL: the change log names the token, but
-- can't tell an agent's tool call from his own CLI.

ALTER TABLE timeentries ADD COLUMN agent TEXT;
