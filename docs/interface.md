# Terminal interface

Ainz uses the dense buffer layout of IRC clients: a channel topic at the top, the conversation
on the left, an agent roster on the right, and activity, status, and input rows at the bottom.
The design takes its cues from irssi and BitchX.

## Read the buffer

```text
#main · Inspect the buffer wrapping
15:31 <you> Check the terminal layout.
15:31 <Ainz> The nick and message share a line. Longer messages
            wrap under the text, keeping the buffer easy to scan.
15:31     ▸ shell  cargo test
15:32   *** Completed · 8s
```

Answers render terminal Markdown: headings, emphasis, lists, links, tables, inline code, and
fenced code. Formatting adapts to the available width. The renderer is
[termweave](../crates/termweave/readme.md), a separate crate with ANSI and Ratatui output.
A call that overruns the buffer hangs under its own text the way a message does.

What a tool returns is not trusted: a fetched page, a file in someone else's repository, or a
command's output can carry terminal escape sequences. Everything the buffer draws, messages and
calls alike, has its control characters replaced with the pictures for them, so nothing a tool
reports can drive the terminal.

Rows are laid out once per message and kept while it is on screen, so a long buffer costs the
same to draw as a short one. What has scrolled away keeps only its height.

The title uses a short excerpt of the selected agent's task. While a tool runs, its name and
subject appear there too. Switching agents switches the topic; a finished agent retains its task.
These labels come from existing run data and do not require another model call.

## Know when a run ends

The activity row reports **Working**, **Responding**, **Running tools**, or **Waiting for approval**
with elapsed time. A quiet provider is still active while this row says Working.

**Completed**, **Cancelled**, or **Failed** remains visible above the prompt until the next run.
A matching marker stays in the transcript. Completion waits for end hooks; requesting cancellation
alone is not a completion signal. A run longer than ten seconds can ring the terminal bell.

`Esc` or `Ctrl+C` cancels a running turn, including during tools, compaction, and hooks. A second
`Ctrl+C` abandons a run that has not responded. Finished tool results remain in the conversation;
cancellation does not undo effects a tool already completed.

## Navigate and steer

| Control | Action |
| --- | --- |
| `Ctrl+L` | Toggle the right-hand roster; remembers the choice |
| `Cmd+R` on macOS / `Super+R` elsewhere | Open or refresh the Synapse mesh roster |
| `Ctrl+1` | Main agent |
| `Ctrl+2` through `Ctrl+9` | Subagent transcripts |
| `Ctrl+=` / `Ctrl+-` | Cycle agents |
| `/agent N` | Select an agent when the terminal cannot send those key chords |
| Wheel, `PageUp` / `PageDown`, `Shift+Up` / `Shift+Down` | Read earlier buffer output |
| `Ctrl+End` | Return to the latest output |
| `Ctrl+O` | Expand or collapse captured tool output, including live output |

Reading earlier output holds your position as new text arrives. Agent key chords require a
terminal supporting the kitty keyboard protocol; the slash command works without it.

Text submitted during a run is steering for the next safe conversation boundary. Up to 32
messages can wait, each at most 64 KiB. A full or closing queue reports the reason and keeps the
draft in the prompt. Cancellation uses a separate signal and does not wait behind steering.

## Edit the prompt

`Up` and `Down` navigate prompt history and return to your draft. `Alt+Left` and `Alt+Right`
move by word; `Ctrl+A` / `Ctrl+E` move to the beginning and end. `Ctrl+U`, `Ctrl+K`, and `Ctrl+W`
cut before the cursor, after it, or the previous word. `Shift+Enter`, or a trailing backslash,
adds a newline. `/vim` enables modal editing.

`/` opens command search; `@` completes workspace paths. Pressing `Esc` twice while idle rewinds
the last prompt and returns it for editing. Drag across transcript text to use your terminal's
normal selection and copy commands.

### Copy links and code

A drag across a wrapped link picks up the row breaks, the hanging indent, and the buffer's
border. So a finished reply that holds links or fenced code ends with a copy row, one numbered
chip for each:

```text
15:48 <Ainz> 1. Slow requests by route
             https://console.cloud.google.com/logs/query;query=resource.type%3D…
             copy ⧉ 1 console.cloud.google.com/logs/query;query…  ⧉ 2 code: resource.type=…
```

`/copy N` puts the Nth link or block from the latest reply on the clipboard, whole and
unwrapped; `/copy` alone copies the entire reply. In the full-screen buffer a link chip is also a
terminal hyperlink, so `Cmd+click` opens it and the terminal's own "Copy Link" copies it.

Turn on **Clickable copy** in `/settings` (`mouse = true` under `[ui]`) to copy any chip with a
click; the chip shows a tick for a moment. Ainz then takes the mouse, so a plain drag no longer
selects text: hold `Shift` (`Option` in iTerm2) while dragging. The setting applies at the next
launch.

Copies go to the terminal through OSC 52, which reaches your own clipboard over ssh, and
locally to `pbcopy`, `wl-copy`, `xclip`, or `xsel` as well. Over ssh in iTerm2, turn on
"Applications in terminal may access clipboard" for OSC 52 to land.

### Images

`Ctrl+V` attaches the image on the clipboard, such as a screenshot. `Cmd+V` pastes text only,
because the terminal handles it before Ainz sees it. Dragging image files onto the prompt, or
pasting their paths, attaches them too. Each image appears as `[Image #1]` where the cursor
was, with a count at the right of the prompt. Write around the placeholder, or delete it to
drop the image; one backspace at its end removes all of it. The prompt sends the images whose
placeholders remain. `/image PATH PROMPT` attaches an image and sends the prompt in one step.

On macOS the clipboard is read with `osascript`. On Linux it is read with `wl-paste` or
`xclip`, whichever is installed. A copied image file is attached directly. Clipboard images
are written to `ainz/clipboard` under your cache directory, readable only by you.

### Goals

`/goal TEXT` sets an objective and starts on it. After each turn that does not end with the
model saying `GOAL MET` or `GOAL BLOCKED: reason`, another turn follows automatically, up to
25. A goal pauses when a turn fails or is cancelled, when you have started typing, or when
it reaches 25 turns. `/goal` shows the current goal, `/goal continue` resumes it (with 25 more
turns if it ran out), and `/goal clear` drops it.

## Customize the session

`/header mascot` selects the mascot at a size suited to the terminal. `/header mascotascii`
selects the plain ASCII version. `/headers` lists available artwork; `/header NAME` previews
and remembers a choice without clearing the conversation. Both commands discover newly added
files, so artwork installed while Ainz is running is available immediately.

Use the [masthead studio](https://wess.io/ainz/masthead/) to draw or extend a header and copy an
installation command. See [headers](headers.md) for files, paths, and limits.

[Lua configuration](lua.md) customizes the session in code: options, keymaps, slash
commands, columns beside the transcript, the status bar, and the topic line. `/source`
reloads your scripts, `/lua CODE` runs Lua in the session, and `/trust` lets a project's
`.ainz/init.lua` run.

`/settings`, `/config`, and F2 open [settings](settings.md), with sections, search, status-bar
customization, and shortcut recording. `/model` searches saved models across providers and
offers Auto strategies when configured. `/provider` opens setup. `/inline` chooses the
terminal's own scrollback instead of the full-screen buffer on the next launch. Inline mode
has no agent roster or full-screen header preview. Expanded tool output already flushed into
terminal scrollback retains its formatting.

Line stamps use the clock of the machine the buffer is being read on.

Use the [Theme Designer](https://wess.io/ainz/theme/) to change chat colors. `/themes` lists
installed palettes; `/theme NAME` applies or reloads one immediately, and `/theme default` resets
it. See [themes](themes.md) for the file format and scope. Nick formats keep the IRC layout; `/statusline` customizes the status fields.

Use `ainz --detach` to leave an agent running. `Ctrl+B D` detaches, `Ctrl+B S` switches
sessions, and `ainz attach` reconnects. See [background sessions](sessions.md) for naming,
attention badges, and optional notifications.
