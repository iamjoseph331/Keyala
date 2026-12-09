-- Keyala For Agents, thin slice: a local agent (Claude Code through the keyala-agent MCP server) pairs with
-- POST /v1/agent/connect and gets a grant of kind 'agent': every call asks, the policy is locked, it expires 24 h
-- after approval. `client_label` is what the agent says it is, never verified.
ALTER TABLE grants ADD COLUMN kind TEXT NOT NULL DEFAULT 'app'; -- app | agent
ALTER TABLE grants ADD COLUMN client_label TEXT;
ALTER TABLE connect_codes ADD COLUMN kind TEXT NOT NULL DEFAULT 'app';
ALTER TABLE connect_codes ADD COLUMN client_label TEXT;
-- Agent grants belong to this built-in app (grants and requests join apps). It has no owner and no usable
-- secret: the hash matches no token.
INSERT OR IGNORE INTO apps (id, name, secret_hash, created_at)
  VALUES ('app_local_agent', 'Local agent', 'none', '2026-12-09T00:00:00.000Z');
