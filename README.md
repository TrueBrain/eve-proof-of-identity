# EVE proof of identity

A fleet boss and a fleet member, each with their own app, want to talk through a relay. They want to
be sure who is on the other side, without having to trust that relay, or any other third party.

EVE Online already gives every player a signed statement of who they are: the token of the EVE SSO.
You cannot simply show that to someone, as they could then use it to pass for you. With a
[GQ proof](protocol/src/identity/gq.rs) you can prove that you have CCP's signature, without showing it.

This is a proof of concept. It runs completely in your browser: the relay, the apps, ESI, and
the attackers who try to break it.

## Try it

Open <https://truebrain.github.io/eve-proof-of-identity/>. Or run it yourself. You need [Rust](https://rustup.rs),
[wasm-pack](https://github.com/wasm-bindgen/wasm-pack) and Python 3.

    rustup target add wasm32-unknown-unknown
    cargo install wasm-pack
    make serve

Then open <http://localhost:8080/>.

There are two ways to play:

* **Simulated characters**: no login needed.
* **EVE characters**: log in with two or more characters. Tokens stay in the browser tab.

## Where is what

| Folder | What |
|---|---|
| [`protocol/`](protocol/src/lib.rs) | **The actual protocol.** No network, no clock, no WebAssembly: just bytes in, bytes out |
| [`protocol/vectors/`](protocol/vectors) | A complete handshake with every value written out, to check a port to another language |
| [`simulator/`](simulator/src/lib.rs) | Everything around it: relay, mocked ESI, fake SSO, the fleet you play with, the attacks |
| [`web/`](web/app.js) | The web page, and logging in with the EVE SSO |
| [`tools/openpubkey-check/`](tools/openpubkey-check/main.go) | Compares our GQ proofs with those of OpenPubkey, the Go implementation |

`simulator` uses `protocol`, never the other way around. Tests are in `tests/`, not between the code.

The protocol answers a few questions, and has a place for each of them:

    protocol/src/
      room.rs         How do we find each other?
      identity/       Who are you? Proving which EVE character you are
      encryption/     How do we talk without anyone listening in, or changing what we say?
      handshake/      Who does what, and when? This puts the others together: start here
      messages.rs     Everything that goes over the wire

## How it works

    member                                         boss
      | -- Hello: key share -----------------------> |
      | <- Reply: key share, [proof as boss] ------- |
      |    check it, or ignore this reply            |
      | -- [proof as member] ----------------------> |
      |                         check it, or close   |
      | <- [ready] --------------------------------- |
      | <----------------- [texts] ----------------> |        [...] = encrypted
      | <---------------- [goodbye] ---------------> |

1. **Find each other.** ESI tells both which fleet they are in, and who the boss is. The hash of the
   fleet ID is the name of the room on the relay.
2. **Agree on a key**, with a [PAKE](protocol/src/encryption/pake.rs). This only works out if both know who the
   boss is. To the relay it all looks random, and gives nothing to test a guess on.
3. **Prove who you are**, with a [GQ proof](protocol/src/identity/proof.rs) that is bound to this session and
   this role. The boss goes first, so members only reveal themselves to the real boss.
4. **Check the fleet.** The member checks that it is the boss, the boss that it is a member.

## What it does not do

* **A good guess of who the boss is can be confirmed.** Whoever knows the fleet and its boss can say
  hello, and then reads the payload of the boss's token: name, character ID, and the `owner` hash.
  They get one guess per handshake, but handshakes are cheap. The protocol counts the ones that fail; to
  warn the user, or to limit them, is up to the app. This is the last attack on the page.
* **The other side sees your whole token payload**, except for the signature. That is why the token in
  the proof should have `publicData` only.
* **The relay sees metadata**: IP addresses, who talks to whom and when, and roughly how much. It can
  also find the fleet ID by trying them all.
* **The relay can always block.** It can drop messages or break a connection, but not read or change them.
* **It only works as long as CCP signs with RSA** (RS256). If that changes,
  [`GqProofs`](protocol/src/identity/proof.rs) has to be replaced by something else.
* **It had no independent review, and is not constant-time.** The GQ code uses a general big-number library. Do not
  use this for real before both are fixed.

## Porting it

`protocol/` needs these from the other language: big numbers, SHA-256, SHA-512, SHAKE256, HKDF, Argon2id,
ChaCha20-Poly1305, and ristretto255 (for example from libsodium). Then make it reproduce
[`handshake.json`](protocol/vectors/handshake.json).

## Testing

    make test               # all tests, including every attack
    make check-openpubkey   # let OpenPubkey verify our proofs; needs Go

Every attack is tested with everything in place, and then once more without the one thing that is supposed
to stop it. It has to fail the first time, and to work the second time. It also has to fail with all the
*other* protections switched off, so none of them is there for nothing. There are two exceptions:

* Messing with the messages is stopped by the encryption itself, and that cannot be switched off.
* A good guess of who the boss is always works. That is the known limit above.

## The client ID

[`web/config.js`](web/config.js) has the client ID of this demo. That is not a secret. If you fork this,
register your own on <https://developers.eveonline.com/>, and change the callback URLs in that same
file. A real app needs a client ID of its own: it is how the protocol tells tokens of your app from
those of others.

## License

[MIT](LICENSE)
