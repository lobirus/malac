// The conversation as a tree: going back to an earlier point, and copying it
// into a new tab. `/tree`, `/rewind` and `/fork` open the same list.

import { firstLine, h, modal, toast, truncate } from "./dom.js";
import { icon } from "./icons.js";
import { conversationPoints, forkAgent, navigate, rewindAgent } from "./store.js";

const MODES = {
  tree: { title: "Conversation tree", hint: "Every branch of this conversation. Pick a point to continue from there." },
  rewind: { title: "Rewind", hint: "Pick a message to go back to before it. What came after stays in the conversation tree." },
  fork: { title: "Fork", hint: "Pick a point to continue from there in a new tab." },
};

const KIND_ICONS = { prompt: "user", answer: "sparkle", stopped: "stop", compaction: "compress" };

/**
 * Lists where `agent`'s conversation can go back to. `onDraft` gets the text
 * of a message that was gone back to, to be changed and sent again.
 */
export async function openBranches(agent, mode, onDraft) {
  let points;
  try {
    points = await conversationPoints(agent);
  } catch (error) {
    return toast(error.message, "error");
  }
  const rows = rowsFor(points, mode);
  if (!rows.length) return toast("There is nothing to go back to yet", "warning");
  const last = points.findLast((p) => p.current);

  const run = async (point, fork) => {
    handle.close();
    try {
      if (fork) {
        const copy = await forkAgent(agent, point.after);
        navigate({ name: "tab", tab: copy.tab, agent: copy.agent });
      } else {
        await rewindAgent(agent, point.after);
      }
      if (point.kind === "prompt") onDraft(point.text);
    } catch (error) {
      toast(error.message, "error");
    }
  };

  const row = ({ point, depth }) =>
    h(
      "li",
      { class: `branch-row${point.current ? "" : " aside"}`, style: `--depth: ${depth}` },
      h(
        "button",
        { class: "list-row", type: "button", "aria-current": point === last ? "true" : null, title: truncate(point.text, 600), onclick: () => run(point, mode === "fork") },
        icon(KIND_ICONS[point.kind], 14),
        h("span", { class: `ellipsis${point.kind === "prompt" ? " strong" : ""}` }, firstLine(point.text)),
        point === last ? h("span", { class: "pill" }, "here") : null,
      ),
      mode === "tree" && point.after != null
        ? h("button", { class: "icon-button small", type: "button", "aria-label": "Continue from here in a new tab", title: "Continue from here in a new tab", onclick: () => run(point, true) }, icon("branch", 14))
        : null,
    );

  const handle = modal({
    title: MODES[mode].title,
    className: "branches-modal",
    body: h("div", {}, h("p", { class: "muted small" }, MODES[mode].hint), h("ul", { class: "branch-list" }, rows.map(row))),
    footer: h("button", { class: "button", type: "button", onclick: () => handle.close() }, "Cancel"),
    initialFocus: (box) => [...box.querySelectorAll(".branch-row .list-row")].at(-1),
  });
}

/** The points to offer. In the tree, branches left behind come first and are indented. */
function rowsFor(points, mode) {
  const flat = (list) => list.map((point) => ({ point, depth: 0 }));
  if (mode === "rewind") return flat(points.filter((p) => p.current && p.kind === "prompt"));
  if (mode === "fork") return flat(points.filter((p) => p.current && p.after != null));
  const rows = [];
  // Depth first; a point without siblings stays at its parent's depth.
  const next = [{ parent: null, depth: 0 }];
  while (next.length) {
    const { parent, depth } = next.pop();
    if (parent) rows.push({ point: parent, depth });
    const children = points.filter((p) => (p.parent ?? null) === (parent?.entry ?? null)).sort((a, b) => Number(b.current) - Number(a.current));
    const main = Math.max(0, children.findIndex((p) => p.current));
    children.forEach((child, i) => next.push({ parent: child, depth: depth + Number(i !== main) }));
  }
  return rows;
}
