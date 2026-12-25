// The parts of the protocol that can be switched off, in plain words.

export const CHECKS = {
  format: { name: "Readable" },
  signature: { name: "Signature", off: "Accept proofs without checking CCP's signature (GQ)" },
  session: { name: "Session", off: "Accept proofs that were made for another session" },
  role: { name: "Role", off: "Accept a boss's proof from a member, and the other way around" },
  issuer: { name: "Issuer" },
  client_id: { name: "Client ID", off: "Accept tokens from other EVE apps" },
  expiry: { name: "Expiry", off: "Accept expired tokens" },
  character: { name: "Boss", off: "Members accept anyone as the boss" },
};

/** What stops an attack, and how to switch that off in the settings. */
export function guardOf(attack) {
  const { kind, check } = attack.guard;
  switch (kind) {
    case "check":
      return { name: `the ${CHECKS[check].name} check`, off: (s) => ({ ...s, skip: [...new Set([...s.skip, check])] }) };
    case "fleet":
      return { name: "the fleet check", off: (s) => ({ ...s, check_fleet: false }) };
    case "pake":
      return { name: "the PAKE", off: (s) => ({ ...s, pake: false }) };
    case "encryption":
      return { name: "the encryption itself, which cannot be switched off" };
    default:
      return { name: "nothing" };
  }
}
