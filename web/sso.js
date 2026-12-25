// Logging in with the EVE SSO, from the browser, without a secret (PKCE).
//
//   1. log in with a few scopes             -> a refresh token
//   2. refresh, asking for publicData only  -> the identity token, which goes into the GQ proof
//
// Everything is kept in this browser tab only (sessionStorage), and is gone when you close it.

import { CALLBACK_URL, CLIENT_ID, IDENTITY_SCOPES, LOGIN_SCOPES } from "./config.js";

const SSO = "https://login.eveonline.com";

const load = (key, otherwise) => JSON.parse(sessionStorage.getItem(key)) ?? otherwise;
const save = (key, value) => sessionStorage.setItem(key, JSON.stringify(value));

/** Everyone who logged in: { id, name, loginScopes, identityToken, refreshToken, problem } */
export const characters = () => load("characters", []);

function saveCharacter(character) {
  const all = characters();
  const index = all.findIndex((other) => other.id === character.id);
  if (index < 0) all.push(character);
  else all[index] = character; // keep the order: the first one is the boss in the attacks
  save("characters", all);
}

export function forget(id) {
  save("characters", characters().filter((character) => character.id !== id));
}

const base64url = (bytes) =>
  btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
const random = () => base64url(crypto.getRandomValues(new Uint8Array(32)));

/** The payload of a token. Not verified: that is up to the Rust code. */
export function readToken(token) {
  const part = (index) => {
    const base64 = token.split(".")[index].replaceAll("-", "+").replaceAll("_", "/");
    return JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))));
  };
  const [header, payload] = [part(0), part(1)];
  return { header, payload, scopes: [payload.scp ?? []].flat() };
}

/** Leave this page, to log in. We come back at CALLBACK_URL. */
export async function login(scopes = LOGIN_SCOPES) {
  // Only we know the verifier. The SSO gets its hash now, and the verifier itself when we collect
  // the tokens. So a code that somebody intercepts is worthless.
  const attempt = { state: random(), verifier: random() };
  save("login", attempt);
  const hash = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(attempt.verifier));
  location.assign(`${SSO}/v2/oauth/authorize?` + new URLSearchParams({
    response_type: "code",
    client_id: CLIENT_ID,
    redirect_uri: CALLBACK_URL,
    scope: scopes,
    state: attempt.state,
    code_challenge: base64url(new Uint8Array(hash)),
    code_challenge_method: "S256",
  }));
}

/** If we just came back from a login: finish it. Returns whether we did. */
export async function finishLogin() {
  const answer = new URLSearchParams(location.search);
  if (!answer.has("code") && !answer.has("error")) return false;
  history.replaceState(null, "", location.pathname); // do not keep the code in the address bar

  const attempt = load("login", null);
  sessionStorage.removeItem("login");
  if (!attempt || answer.get("state") !== attempt.state) {
    throw new Error("This login was not started here. Please try again.");
  }
  if (answer.has("error")) {
    throw new Error(`The SSO says: ${answer.get("error_description") ?? answer.get("error")}`);
  }

  const tokens = await requestTokens({
    grant_type: "authorization_code",
    code: answer.get("code"),
    code_verifier: attempt.verifier,
  });
  const { payload, scopes } = readToken(tokens.access_token);
  const character = {
    id: Number(payload.sub.split(":").pop()),
    name: payload.name,
    loginScopes: scopes,
    refreshToken: tokens.refresh_token,
    identityToken: tokens.access_token,
  };
  saveCharacter(character);
  if (hasMoreThanNeeded(scopes)) await narrow(character);
  return true;
}

const hasMoreThanNeeded = (scopes) => scopes.some((scope) => scope !== IDENTITY_SCOPES);

/** Use the refresh token to get an access token with only publicData. */
async function narrow(character) {
  const updated = { ...character, problem: null };
  try {
    const tokens = await requestTokens({
      grant_type: "refresh_token",
      refresh_token: character.refreshToken,
      scope: IDENTITY_SCOPES,
    });
    updated.identityToken = tokens.access_token;
    // It may change on every refresh, and then the old one no longer works.
    updated.refreshToken = tokens.refresh_token ?? character.refreshToken;
    const { scopes } = readToken(tokens.access_token);
    if (hasMoreThanNeeded(scopes)) {
      updated.problem = `Asked for ${IDENTITY_SCOPES} only, but got: ${scopes.join(", ")}`;
    }
  } catch (error) {
    updated.problem = `Could not get a token with only ${IDENTITY_SCOPES}. ${error.message}`;
  }
  saveCharacter(updated);
  return updated;
}

/** Make sure that all identity tokens are valid for a while. */
export async function refreshTokens() {
  const soon = Date.now() / 1000 + 120;
  const isStale = (character) => readToken(character.identityToken).payload.exp <= soon;
  for (const character of characters().filter(isStale)) {
    const updated = await narrow(character);
    if (isStale(updated)) {
      throw new Error(`The login of ${character.name} has expired. ${updated.problem ?? ""}`);
    }
  }
}

async function requestTokens(parameters) {
  const response = await fetch(`${SSO}/v2/oauth/token`, {
    method: "POST",
    body: new URLSearchParams({ client_id: CLIENT_ID, ...parameters }),
  });
  const answer = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw new Error(`The SSO says: ${answer.error_description ?? answer.error ?? response.status}`);
  }
  return answer;
}

/** The public keys of the EVE SSO. */
export async function fetchKeys() {
  const response = await fetch(`${SSO}/oauth/jwks`);
  if (!response.ok) throw new Error(`Cannot get the keys of the EVE SSO: ${response.status}`);
  return response.text();
}
