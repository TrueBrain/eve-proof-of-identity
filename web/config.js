// The client ID of this demo. This is not a secret: it is visible in the address bar at every login.
// Forking this? Register your own on https://developers.eveonline.com/ with the callback URL below.
export const CLIENT_ID = "5aeb969af9f247b081f8ad68c0d63320";

// Has to be exactly the callback URL that is registered for the client ID.
export const CALLBACK_URL = "http://localhost:8080/";

// What we ask for at login. The second one is not used, as ESI is mocked. It is there to show that
// we can get rid of it: the token that goes into the proof should have as few scopes as possible.
export const LOGIN_SCOPES = "publicData esi-fleets.read_fleet.v1";
export const IDENTITY_SCOPES = "publicData";
