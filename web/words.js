// The parts of the protocol that an attack can run into, in plain words.

export const CHECKS = {
  format: "Format check",
  signature: "Signature check",
  session: "Session check",
  role: "Role check",
  issuer: "Issuer check",
  client_id: "App check",
  expiry: "Expiry check",
  character: "Boss check",
};

const OTHERS = { fleet: "Fleet check", new_boss: "New boss check", pake: "PAKE", encryption: "Encryption", nothing: "Nothing" };

/** What stops this attack. */
export const guardName = ({ guard }) => CHECKS[guard.check] ?? OTHERS[guard.kind];
