# Agent Client Protocol

`ainz acp` serves the [Agent Client Protocol](https://agentclientprotocol.com) on stdin and
stdout, so an editor or another harness that speaks ACP can drive Ainz without Ainz-specific
code. It uses your normal configuration: provider, model, permissions, rules, plugins, skills,
and MCP servers.

Register it with a client as a custom agent whose command is `ainz` and whose arguments are
`["acp"]`. In Zed:

```json
{
  "agent_servers": {
    "Ainz": { "command": "ainz", "args": ["acp"] }
  }
}
```

## What it supports

| ACP | Ainz |
| --- | --- |
| `initialize` | Protocol version 1, session loading, image and embedded-context prompts |
| `session/new` | A new Ainz session rooted at the client's `cwd` |
| `session/load` | An existing Ainz session by id; its conversation is replayed as updates |
| `session/prompt` | One turn; text, file links, embedded files, and images |
| `session/cancel` | Cancels the running turn, which answers with `stopReason: "cancelled"` |
| `session/request_permission` | Sent for each call the permission mode and rules leave open |
| `session/update` | Message and thought chunks, tool calls and their results, and the plan |

Choosing **Always allow** at a permission question allows that tool for the rest of the
session. Standing `[rules]` still decide first, and `--permissions` or `--yeet` work as they do
anywhere else.

Sessions are saved where `ainz resume` and `ainz sessions` find them, so a conversation started
in an editor can be continued in the terminal. Pass `--no-save` to keep them out of the store.

## Limits

One prompt runs at a time. While it runs, Ainz reads the client's permission answers and
cancels; any other request gets an error until the turn ends. The client's own MCP server list
is not used yet, and Ainz does not ask the client for file or terminal access; its tools work on
the filesystem directly. Audio prompts are refused. A subagent's own stream stays inside Ainz:
the client sees the call that started it and the result.

For a protocol that exposes Ainz-specific state, such as steering and the full session, use
[JSON-RPC mode](rpc.md).
