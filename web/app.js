// The buttons. All the real work happens in Rust: see simulator/src/wasm.rs for what we can call.

import init, { attacks as listAttacks, Simulator } from "./pkg/eve_gq_simulator.js";
import { CALLBACK_URL, CALLBACK_URLS, CLIENT_ID, IDENTITY_SCOPES } from "./config.js";
import { h } from "./html.js";
import * as player from "./player.js";
import * as sso from "./sso.js";
import { canSwitchOff, guardName } from "./words.js";

const $ = (id) => document.getElementById(id);

let simulator = null; // null: not enough characters yet
let attackGroups = [];
let fleetStory = { lanes: [], steps: [] };
let fleetLeaks = [];
const outcomes = new Map(); // of the attacks, see outcomeOf()
let watching = null; // the open attack: { attack, isProtected }

const source = () => document.querySelector("[name=source]:checked").value;
const tab = () => document.querySelector("[name=tab]:checked").value;

// What was filled in, as everything is drawn again after every click.
let draft = {};

// --- Starting over ---

async function restart() {
  fleetStory = { lanes: [], steps: [] };
  fleetLeaks = [];
  outcomes.clear();
  watching = null;
  draft = { text: "Align to the gate", speaker: null, boss: null, members: null };
  simulator?.free();
  simulator = null;
  try {
    if (source() === "simulated") {
      simulator = Simulator.simulated();
    } else if (sso.characters().length >= 2) {
      await sso.refreshTokens();
      const tokens = JSON.stringify(identityTokens());
      simulator = Simulator.real(await sso.fetchKeys(), CLIENT_ID, tokens);
    }
  } finally {
    showTab();
  }
}

const identityTokens = () => sso.characters().map((character) => character.identityToken);

/** Real tokens expire. Replace them just before we need them. */
async function keepTokensFresh() {
  if (source() !== "eve") return;
  await sso.refreshTokens();
  for (const token of identityTokens()) simulator.replace_token(token);
}

// --- Your fleet ---

async function act(action) {
  await keepTokensFresh();
  const { lanes, steps, leaks } = JSON.parse(simulator.act(JSON.stringify(action)));
  fleetStory.steps.push(...steps);
  fleetLeaks = leaks;
  player.extended(lanes);
}

function drawFleet() {
  const { relay_is_on, fleet_id, characters } = JSON.parse(simulator.status());
  const boss = characters.find((character) => character.is_boss);
  const talkers = characters.filter((character) => character.can_talk);
  const button = (text, action, disabled = false) =>
    h("button", { disabled, onclick: () => attempt(() => act(action)) }, text);

  const relay = h("section", {},
    h("h2", {}, "1. Relay"),
    relay_is_on ? h("p", { class: "quiet" }, "Running.") : button("Start the relay", { do: "start_relay" }));

  const picker = () => {
    draft.boss ??= characters[0].id;
    // Leave the last one out, so there is someone to join later.
    draft.members ??= characters.slice(0, Math.max(2, characters.length - 1)).map((c) => c.id);
    const choose = (id) => (event) => {
      const others = draft.members.filter((member) => member !== id);
      draft.members = event.target.checked ? [...others, id] : others;
    };
    const rows = characters.map(({ id, name }) => h("li", {},
      h("label", {}, h("input", { type: "checkbox", checked: draft.members.includes(id), onchange: choose(id) }), name),
      h("label", {}, h("input", { type: "radio", name: "boss", checked: draft.boss === id,
        onchange: () => (draft.boss = id) }), "boss")));
    return [h("ul", { class: "people" }, rows),
      h("button", { onclick: () => attempt(() => act({
        do: "create_fleet", boss: draft.boss, members: draft.members })) }, "Form the fleet")];
  };

  const person = (character) => h("li", {},
    h("span", {}, h("strong", {}, character.name),
      h("small", {}, character.is_boss ? "boss" : character.in_fleet ? "in the fleet" : "not in the fleet",
        character.can_talk ? ", connected" : character.is_closed ? ", session closed" : character.connected ? ", waiting" : "")),
    h("span", { class: "buttons" },
      character.connected
        ? button("Stop app", { do: "disconnect", id: character.id })
        : button("Start app", { do: "connect", id: character.id }, !relay_is_on || !character.in_fleet),
      !character.is_boss && button(character.in_fleet ? "Leave" : "Join",
        { do: "set_in_fleet", id: character.id, in_fleet: !character.in_fleet }),
      !character.is_boss && character.in_fleet && button("Make boss", { do: "change_boss", id: character.id })));

  const fleet = h("section", {},
    h("h2", {}, "2. Fleet ", h("small", {}, "ESI is mocked")),
    ...(boss ? [
      h("ul", { class: "people" }, characters.map(person)),
      h("div", { class: "buttons" },
        button("Wait 5 seconds", { do: "wait", seconds: 5 }),
        button("Wait 90 seconds", { do: "wait", seconds: 90 })),
      h("p", { class: "quiet" }, "The boss's app only sees who joined or left when it asks ESI again."),
    ] : picker()));

  const speaker = talkers.find((c) => c.id === draft.speaker) ?? talkers[0];
  const text = h("input", { type: "text", value: draft.text, "aria-label": "Text", maxlength: 200,
    oninput: (event) => (draft.text = event.target.value) });
  const who = h("select", { "aria-label": "Who", onchange: () => (draft.speaker = Number(who.value)) },
    talkers.map((c) => h("option", { value: c.id, selected: c === speaker }, c.name)));
  const talk = h("section", {},
    h("h2", {}, "3. Talk"),
    talkers.length
      ? h("form", { onsubmit: (event) => {
          event.preventDefault();
          attempt(() => act({ do: "say", id: speaker.id, text: draft.text }));
        } }, who, text, h("button", {}, "Send"))
      : h("p", { class: "quiet" }, "Start the apps of the boss and of a member first."));

  $("fleet").replaceChildren(relay, fleet, talk, fleet_id ? leakReport(fleetLeaks) : "");
}

function leakReport(leaks) {
  return leaks.length
    ? h("p", { class: "leaks bad" }, `Found in the relay's traffic: ${leaks.join(", ")}.`)
    : h("p", { class: "leaks good" }, "Searched all of the relay's traffic: no character name, character ID or token signature in there.");
}

// --- Attacks ---

// Every attack comes in two versions: with everything in place, and without what stops it.
const outcomeOf = (attack, isProtected) => outcomes.get(`${attack.id} ${isProtected}`);

function runAttack(attack, isProtected) {
  outcomes.set(`${attack.id} ${isProtected}`, JSON.parse(simulator.attack(attack.id, isProtected)));
}

async function openAttack(attack) {
  await keepTokensFresh();
  runAttack(attack, true);
  if (canSwitchOff(attack)) runAttack(attack, false);
  watch(attack, true);
}

/** Play one version of an attack. */
function watch(attack, isProtected) {
  watching = { attack, isProtected };
  showTab(0);
  draw();
  document.querySelector(".open").scrollIntoView({ block: "nearest" });
}

function closeAttack() {
  watching = null;
  showTab();
  draw();
}

async function tryAll() {
  await keepTokensFresh();
  attackGroups.flatMap((group) => group.attacks).forEach((attack) => runAttack(attack, true));
  closeAttack();
}

const verdict = ({ succeeded }) => succeeded
  ? h("span", { class: "verdict got-through" }, "Got through")
  : h("span", { class: "verdict" }, "Stopped");

function drawAttacks() {
  let number = 0;
  const item = (attack) => {
    const isOpen = watching?.attack.id === attack.id;
    const outcome = outcomeOf(attack, true);
    return h("li", { class: isOpen ? "open" : "" },
      h("button", { class: "attack", "aria-expanded": String(isOpen),
        onclick: () => (isOpen ? closeAttack() : attempt(() => openAttack(attack))) },
        h("span", {}, `${++number}. ${attack.title}`), outcome && verdict(outcome)),
      isOpen && h("div", { class: "attack-body" },
        h("p", {}, attack.story),
        h("h3", {}, "What stops it: ", guardName(attack)),
        h("p", {}, attack.protection),
        h("h3", {}, "See what happens"),
        canSwitchOff(attack)
          ? [version(attack, true, `With the ${guardName(attack)}`), version(attack, false, `Without the ${guardName(attack)}`)]
          : version(attack, true, "Play again")));
  };
  $("attacks").replaceChildren(
    h("p", { class: "quiet" }, "All of these are really carried out, against the same code that your fleet uses."),
    h("button", { onclick: () => attempt(tryAll) }, "Try them all"),
    ...attackGroups.map((group) => h("section", {},
      h("h2", {}, group.title),
      h("ol", { class: "attacks" }, group.attacks.map(item)))));
}

function version(attack, isProtected, title) {
  const outcome = outcomeOf(attack, isProtected);
  return h("button", { class: "version", "aria-pressed": String(watching.isProtected === isProtected),
    onclick: () => watch(attack, isProtected) },
    h("strong", {}, title), verdict(outcome), h("span", { class: "summary" }, outcome.summary));
}

// --- EVE characters ---

function drawLogin() {
  $("login").hidden = source() !== "eve";
  const characters = sso.characters();
  const card = (character) => {
    const { header, payload, scopes } = sso.readToken(character.identityToken);
    const left = Math.round((payload.exp - Date.now() / 1000) / 60);
    const rows = {
      "Scopes at login": character.loginScopes.join(", "),
      "Scopes in the proof": scopes.join(", "),
      "Signed with": header.alg,
      "Subject": payload.sub,
      "Valid for": left > 0 ? `${left} minutes` : "expired, will be refreshed",
    };
    return h("li", {},
      h("div", { class: "buttons" }, h("strong", {}, character.name),
        h("button", { onclick: () => attempt(async () => {
          sso.forget(character.id);
          await restart();
        }) }, "Forget")),
      h("dl", {}, Object.entries(rows).flatMap(([name, value]) => [h("dt", {}, name), h("dd", {}, value)])),
      character.problem && h("p", { class: "leaks bad" }, character.problem),
      character.problem && h("button", { onclick: () => attempt(() => sso.login(IDENTITY_SCOPES)) },
        `Log in again, with only ${IDENTITY_SCOPES}`));
  };
  $("login").replaceChildren(h("div", {},
    h("h2", {}, "Characters"),
    h("ul", { class: "characters" }, characters.map(card)),
    CALLBACK_URL
      ? h("button", { class: "primary", onclick: () => attempt(() => sso.login()) },
          characters.length ? "Log in another character" : "Log in with the EVE SSO")
      : h("p", { class: "leaks bad" }, `Logging in only works on ${CALLBACK_URLS.join(" and ")}`),
    characters.length >= 2 && !simulator && h("button", { onclick: () => attempt(restart) }, "Try again"),
    h("p", { class: "quiet" }, characters.length < 2
      ? "This takes at least two characters. The first one becomes the boss in the attacks."
      : "Tokens stay in this browser tab, and are gone when you close it.")));
}

// --- Drawing everything ---

function draw() {
  drawLogin();
  $("tabs").hidden = !simulator;
  $("fleet").hidden = !simulator || tab() !== "fleet";
  $("attacks").hidden = !simulator || tab() !== "attacks";
  if (simulator) {
    drawFleet();
    drawAttacks();
  }
}

/** Show the story that belongs to the tab. `from`: how many of its steps to show right away. */
function showTab(from = Infinity) {
  const isFleet = tab() === "fleet";
  const attack = isFleet ? null : watching;
  const story = isFleet ? fleetStory : attack ? outcomeOf(attack.attack, attack.isProtected).story : { lanes: [], steps: [] };
  player.setEmptyText(!simulator ? (sso.characters().length < 2 ? "Log in with two characters to begin." : "Not ready yet.")
    : isFleet ? "Start the relay to begin."
    : "Pick an attack, and see how far it gets.");
  player.setWarning(attack && !attack.isProtected
    ? `This is without the ${guardName(attack.attack)}, to see what it is for. The real protocol always has it.` : "");
  player.show(story, from);
}

/** Do something, and tell the user if it goes wrong. One thing at a time: a refresh token may only
 *  work once, so we should never use the same one twice. */
let queue = Promise.resolve();
function attempt(action) {
  queue = queue.then(() => run(action));
  return queue;
}

async function run(action) {
  $("toast").hidden = true;
  try {
    await action();
  } catch (error) {
    $("toast").textContent = error.message;
    $("toast").hidden = false;
  }
  draw();
}

document.querySelectorAll("[name=source]").forEach((input) => {
  input.onchange = () => attempt(restart);
});
document.querySelectorAll("[name=tab]").forEach((input) => {
  input.onchange = () => { showTab(); draw(); };
});
$("toast").onclick = () => ($("toast").hidden = true);

await init();
attackGroups = JSON.parse(listAttacks());
await attempt(async () => {
  try {
    if (await sso.finishLogin()) document.querySelector("[name=source][value=eve]").checked = true;
  } finally {
    await restart();
  }
});
