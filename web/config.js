// The client ID of this demo. This is not a secret: it is visible in the address bar at every login.
// Forking this? Register your own on https://developers.eveonline.com/ with the callback URLs below.
export const CLIENT_ID = "5aeb969af9f247b081f8ad68c0d63320";

// Where this page lives. The SSO only sends people back to an address that is registered as a
// callback URL for the client ID, exactly as it is written here.
export const CALLBACK_URLS = ["https://truebrain.github.io/eve-proof-of-identity/", "http://localhost:8080/"];

// The one we are on now. Empty if we are somewhere else, and then logging in is not possible.
const here = location.origin + location.pathname.replace(/index\.html$/, "");
export const CALLBACK_URL = CALLBACK_URLS.find((url) => url === here);

// What we ask for at login. The second one is not used, as ESI is mocked. It is there to show that
// we can get rid of it: the token that goes into the proof should have as few scopes as possible.
export const LOGIN_SCOPES = "publicData esi-fleets.read_fleet.v1";
export const IDENTITY_SCOPES = "publicData";
