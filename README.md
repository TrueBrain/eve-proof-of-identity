# EVE proof of identity

**Can two EVE Online players prove to each other who they are, without having to trust anyone in between?**

Say a fleet boss and a fleet member each run an app, and those apps talk through a relay somewhere on the
internet. The member wants to know that this really is their boss. The boss wants to know that this really is
a member of the fleet. And whoever runs that relay should not be able to fool either of them.

This proof of concept shows that it can be done, with nothing more than the login EVE already has.

**[Try it in your browser](https://truebrain.github.io/eve-proof-of-identity/)**, and see if you can break it.

## What we want to prove

1. **You are who you say you are.** The other side knows which character you are, because the EVE SSO signed for it.
2. **Nobody can reuse your proof.** It is good for one conversation. Neither the other side nor the relay can
   use it to pass for you.
3. **Only the fleet gets in.** Members only talk to the boss of their fleet, and the boss only to its members.
4. **The relay cannot listen in.** It cannot read or change what you say, and is not told who you are.
5. **Nobody else is needed.** There is no central server that vouches for people or keeps a secret. Nothing
   about EVE has to change.

Each of these has its limits. Those are [listed below](#what-it-does-not-do).

## The idea

When you log in with the EVE SSO, the app gets a token: a statement of who you are, signed by the EVE SSO. That is
exactly the proof we need, but you cannot just show it to someone. Whoever has your token can pass for you.

So you don't show the signature. Instead, you prove that you *have* it, with a bit of math called a
Guillou-Quisquater (GQ) proof. The other side can check that against the public keys of the EVE SSO, but learns
nothing they could use themselves. The proof is also tied to this one conversation, so it is worthless anywhere else.

## How it works

1. **Find each other.** ESI tells both which fleet they are in, and who the boss is. They meet on the relay, in a
   room named after a hash of the fleet ID.
2. **Agree on a key.** This only works out if both know who the boss is. The relay sees nothing but random
   numbers, which is no help in guessing who that is. This is called a PAKE.
3. **Prove who you are**, encrypted with that key. The boss goes first, so members only reveal themselves to the
   real boss.
4. **Check the fleet.** The member checks that it is talking to the boss, the boss that it is talking to a member.

After that they can talk, and the relay only passes on what it cannot read. Meanwhile, both keep asking ESI. If
someone leaves the fleet, or it gets another boss, the session is closed: a proof says who you are, not that you
still belong there.

    member                                         boss
      | -- Hello: key share -----------------------> |
      | <- Reply: key share, [proof as boss] ------- |
      |    check it, or ignore this reply            |
      | -- [proof as member] ----------------------> |
      |                         check it, or close   |
      | <- [ready] --------------------------------- |
      | <----------------- [texts] ----------------> |        [...] = encrypted
      | <---------------- [goodbye] ---------------> |

## Can I break it?

That is the best way to see what every part is for. The web page has a list of attacks: forged tokens, stolen
proofs, a relay that sits in the middle, and more. They are really carried out, against the real protocol. For most
of them you can also see what happens *without* the one thing that stops it.

Everything runs in your browser: the apps, the attackers, and stand-ins for the relay and ESI. Use simulated
characters, or log in with two or more of your own; the tokens stay in the browser tab.

## What it does not do

* **A good guess of who the boss is can be confirmed.** Whoever knows the fleet and its boss can say
  hello, and then reads the payload of the boss's token: name, character ID, and the `owner` hash.
  They get one guess per handshake, but handshakes are cheap. The protocol counts the ones that fail; to
  warn the user, or to limit them, is up to the app. This is the last attack on the page.
* **Who is out, stays in until the other side asks ESI again.** That goes for an old boss, and for a member who left.
  ESI caches who the boss is for a minute, and the member list for 5 seconds. What to do if ESI does not answer
  at all is up to the app.
* **The other side sees your whole token payload**, except for the signature. That is why the token in
  the proof should have `publicData` only.
* **The relay sees metadata**: IP addresses, who talks to whom and when, and roughly how much. It can
  also find the fleet ID by trying them all.
* **Anyone in the room can keep the others busy.** A fake boss cannot keep members from the real one, as bad answers
  are ignored. But every hello and every answer takes some work to check. To limit how many someone can send is up to
  the relay and the app.
* **The relay can always block.** It can drop messages or break a connection, but not read or change them.
* **It only works as long as the EVE SSO signs with RSA** (RS256). If that changes, the GQ proof has to be replaced by
  something else.
* **It had no independent review, and is not constant-time.** The GQ code uses a general big-number library. Do not
  use this for real before both are fixed.

---

## For developers

### Run it yourself

You need [Rust](https://rustup.rs), [wasm-pack](https://github.com/wasm-bindgen/wasm-pack) and Python 3.

    rustup target add wasm32-unknown-unknown
    cargo install wasm-pack
    make serve

Then open <http://localhost:8080/>.

[`web/config.js`](web/config.js) has the client ID of this demo. That is not a secret. If you fork this,
register your own on <https://developers.eveonline.com/>, and change the callback URLs in that same
file. A real app needs a client ID of its own: it is how the protocol tells tokens of your app from
those of others.

### Where is what

| Folder | What |
|---|---|
| [`protocol/`](protocol/src/lib.rs) | **The actual protocol.** No network, no clock, no WebAssembly: just bytes in, bytes out |
| [`simulator/`](simulator/src/lib.rs) | Everything around it: relay, mocked ESI, fake SSO, the fleet you play with, the attacks |
| [`web/`](web/app.js) | The web page, and logging in with the EVE SSO |
| [`tools/openpubkey-check/`](tools/openpubkey-check/main.go) | Compares our GQ proofs with those of OpenPubkey, the Go implementation |

`simulator` uses `protocol`, never the other way around. Inside the protocol, every question has its own place:

| In `protocol/src/` | Question |
|---|---|
| [`room.rs`](protocol/src/room.rs) | How do we find each other? |
| [`identity/`](protocol/src/identity/mod.rs) | Who are you? |
| [`encryption/`](protocol/src/encryption/mod.rs) | How do we talk without anyone listening in, or changing what we say? |
| [`handshake/`](protocol/src/handshake/mod.rs) | Who does what, and when? This puts the others together: start here |
| [`messages.rs`](protocol/src/messages.rs) | What goes over the wire? |

### Testing

    make test               # all tests, including every attack
    make check-openpubkey   # let OpenPubkey verify our proofs; needs Go

Every attack is tested with everything in place, and then once more without the one thing that is supposed
to stop it. It has to fail the first time, and to work the second time. It also has to fail with all the
*other* protections switched off, so none of them is there for nothing. There are two exceptions:

* Messing with the messages is stopped by the encryption itself, and that cannot be switched off.
* A good guess of who the boss is always works. That is the known limit above.

### Porting it

To use the protocol in another language, that language needs: big numbers, SHA-256, SHA-512, SHAKE256, HKDF, Argon2id,
ChaCha20-Poly1305, and ristretto255 (for example from libsodium). Then make it reproduce
[`handshake.json`](protocol/vectors/handshake.json): a complete handshake, with every value written out.

## License

[MIT](LICENSE)
