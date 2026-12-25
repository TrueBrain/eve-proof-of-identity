// Shows a story (see simulator/src/story/mod.rs) step by step: the lanes, the arrows and the details.

import { h } from "./html.js";
import { CHECKS } from "./words.js";

const $ = (id) => document.getElementById(id);

let story = { lanes: [], steps: [] };
let shown = 0; // how many steps are visible
let selected = -1;
let timer = null;

/** Show another story. `from`: how many of its steps to show right away. */
export function show(newStory, from = 0) {
  pause();
  story = newStory;
  shown = Math.min(from, story.steps.length);
  selected = shown - 1;
  $("steps").replaceChildren(...story.steps.slice(0, shown).map(row));
  update();
  if (shown < story.steps.length) goOn();
}

/** The story got longer. */
export function extended(lanes) {
  const lanesChanged = JSON.stringify(lanes) !== JSON.stringify(story.lanes);
  story.lanes = lanes;
  if (lanesChanged) show(story, shown);
  else goOn();
}

export function setEmptyText(text) {
  $("empty").textContent = text;
}

// --- Playing ---

function goOn() {
  if ($("autoplay").checked) play();
  else next();
}

function play() {
  clearTimeout(timer);
  if (!next()) return;
  // Give people time to read what comes next, where the story splits.
  timer = setTimeout(play, story.steps[shown].heading ? 2000 : 650);
}

function next() {
  if (shown >= story.steps.length) return false;
  $("steps").append(row(story.steps[shown], shown));
  shown += 1;
  select(shown - 1);
  return shown < story.steps.length;
}

function pause() {
  clearTimeout(timer);
}

function jumpTo(count) {
  pause();
  const target = Math.max(0, Math.min(count, story.steps.length));
  while (shown < target) $("steps").append(row(story.steps[shown], shown++));
  while (shown > target) {
    $("steps").lastChild.remove();
    shown -= 1;
  }
  select(shown - 1);
}

$("first").onclick = () => jumpTo(1);
$("previous").onclick = () => jumpTo(shown - 1);
$("next").onclick = () => { pause(); next(); };
$("last").onclick = () => jumpTo(story.steps.length);
$("autoplay").onchange = () => ($("autoplay").checked ? play() : pause());
document.addEventListener("keydown", (event) => {
  if (event.target.matches("input, select, textarea")) return;
  if (event.key === "ArrowRight") { pause(); next(); }
  if (event.key === "ArrowLeft") jumpTo(shown - 1);
});

// --- Drawing ---

const isAttacker = (id) => story.lanes[laneIndex(id)]?.role === "attacker";
const laneIndex = (id) => story.lanes.findIndex((lane) => lane.id === id);
const laneName = (id) => story.lanes[laneIndex(id)]?.name ?? id;
/** The middle of a lane, in percent of the width. */
const middle = (index) => ((index + 0.5) / story.lanes.length) * 100;

function drawLanes() {
  const roles = { boss: "Fleet boss", member: "Member", relay: "Passes on messages", attacker: "Attacker" };
  $("lanes").replaceChildren(...story.lanes.map((lane) =>
    h("div", { class: `lane ${lane.role}` }, h("strong", {}, lane.name), h("span", {}, roles[lane.role]),
      // The others only know this name, until the lane has proven who it is.
      h("code", { title: "The name of their connection to the relay" }, factsOf(lane.id).get("connection") ?? ""))));
}

/** One step: a message with arrows, or something that happens in one lane.
 *
 *  Shapes and purple tell who does it, red and green how it went. */
function row(step, index) {
  const heading = step.heading && h("p", { class: "heading" }, step.heading);
  return h("li", { class: step.branch ?? "" }, heading, stepButton(step, index));
}

function stepButton(step, index) {
  const from = laneIndex(step.from);
  const to = step.to.map(laneIndex);
  const classes = ["step", step.tone, to.length ? "message" : "action", isAttacker(step.from) ? "by-attacker" : ""];
  const attributes = { class: classes.join(" "), onclick: () => { pause(); select(index); } };
  if (step.tone === "stopped" || step.tone === "got_through") {
    return h("button", attributes, h("strong", {}, step.title), h("span", {}, step.explain));
  }

  const parts = story.lanes.map((lane, i) => {
    const line = h("i", { class: `life ${lane.role}` });
    line.style.left = `${(i / story.lanes.length) * 100}%`;
    line.style.width = `${100 / story.lanes.length}%`;
    return line;
  });

  const points = [from, ...to];
  const [left, right] = [Math.min(...points), Math.max(...points)];
  if (left !== right) {
    const arrow = h("i", { class: "arrow" });
    arrow.style.left = `${middle(left)}%`;
    arrow.style.width = `${middle(right) - middle(left)}%`;
    parts.push(arrow);
    for (const target of to) {
      const head = h("i", { class: `head ${target > from ? "right" : "left"}` });
      head.style.left = `${middle(target)}%`;
      parts.push(head);
    }
    // Everything goes through the relay, unless it is the relay that sends or receives.
    const relay = laneIndex("relay");
    if (relay > left && relay < right) {
      const via = h("i", { class: "via" });
      via.style.left = `${middle(relay)}%`;
      parts.push(via);
    }
  }
  const dot = h("i", { class: "dot" }, { let_through: "✓", refused: "✗" }[step.tone] ?? "");
  dot.style.left = `${middle(from)}%`;
  parts.push(dot);

  // The text starts at the sender, and goes to the side with the most room.
  const label = h("span", { class: "label" }, step.title);
  if (middle(from) <= 50) label.style.left = `${middle(from)}%`;
  else {
    label.style.right = `${100 - middle(from)}%`;
    label.classList.add("to-left");
  }
  parts.push(label);

  return h("button", attributes, parts);
}

function select(index) {
  selected = index;
  update();
  $("steps").children[index]?.scrollIntoView({ block: "nearest" });
}

function update() {
  drawLanes();
  [...$("steps").children].forEach((item, i) => item.lastChild.classList.toggle("selected", i === selected));
  $("steps").classList.toggle("in-what-if", story.steps[selected]?.branch === "what-if");
  const total = story.steps.length;
  $("empty").hidden = total > 0;
  $("lanes").hidden = $("player").hidden = total === 0;
  $("legend-attacker").hidden = !story.lanes.some((lane) => lane.role === "attacker");
  $("position").textContent = `${shown} of ${total}`;
  $("next").disabled = $("last").disabled = shown >= total;
  $("previous").disabled = $("first").disabled = shown <= 1;
  drawDetail(story.steps[selected]);
}

function drawDetail(step) {
  if (!step) {
    $("detail").replaceChildren(h("p", { class: "quiet" }, "Every step is explained here."));
    return;
  }
  const route = step.to.length ? `${laneName(step.from)} → ${step.to.map(laneName).join(", ")}` : laneName(step.from);
  const size = step.wire ? JSON.stringify(step.wire).length.toLocaleString("en") : 0;
  const facts = factsOf(step.from);
  $("detail").replaceChildren(
    h("p", { class: "route" }, route),
    h("h2", { class: `${step.tone} ${isAttacker(step.from) ? "by-attacker" : ""}` }, step.title),
    h("p", {}, step.explain),
    step.gap ? h("p", { class: "gap-explained" }, h("strong", {}, "It would have stopped here. "), step.gap) : "",
    ...(step.checks.length ? [
      h("h3", {}, "The checks"),
      h("ul", { class: "checks" }, step.checks.map((line) => {
        const isIgnored = line.detail.startsWith("Ignored: ");
        return h("li", { class: isIgnored ? "ignored" : line.passed ? "pass" : "fail" },
          h("strong", {}, CHECKS[line.check]), h("span", {}, line.detail));
      })),
    ] : []),
    ...(step.wire ? [
      h("h3", {}, "On the wire ", h("small", {}, `${size} bytes. This is all the relay sees.`)),
      h("pre", {}, pretty(step.wire)),
    ] : []),
    ...(step.inside ? [
      h("h3", {}, "Inside ", h("small", {}, "Encrypted. Only the two ends can read this.")),
      h("pre", { class: "inside" }, pretty(step.inside)),
    ] : []),
    ...(facts.size ? [
      h("h3", {}, `What ${laneName(step.from)} knows now`),
      h("dl", {}, [...facts].flatMap(([name, value]) => [h("dt", {}, name), h("dd", {}, value)])),
    ] : []),
  );
}

/** Everything a lane learned, up to the selected step. */
function factsOf(lane) {
  const isWhatIf = story.steps[selected]?.branch === "what-if";
  const steps = story.steps.slice(0, selected + 1)
    .filter((step) => step.from === lane && !(isWhatIf && step.branch === "real"));
  return new Map(steps.flatMap((step) => step.facts));
}

const pretty = (value) => JSON.stringify(value, (_, v) =>
  typeof v === "string" && v.length > 80 ? `${v.slice(0, 48)}… (${v.length} characters)` : v, 2);
