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

const OTHERS = { fleet: "Fleet check", pake: "PAKE", encryption: "Encryption", nothing: "Nothing" };

/** What stops this attack. */
export const guardName = ({ guard }) => CHECKS[guard.check] ?? OTHERS[guard.kind];

/** Can we show what happens without it? */
export const canSwitchOff = ({ guard }) => guard.kind !== "encryption" && guard.kind !== "nothing";
