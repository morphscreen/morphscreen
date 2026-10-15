// Text rules shared by the validator and the renderers.

/** Emojis never reach the screen, whatever the model wrote. ©, ® and ™ stay. */
export function stripEmoji(s: string): string {
  return s
    .replace(/(?![©®™])\p{Extended_Pictographic}(️|⃣|[\u{1F3FB}-\u{1F3FF}]|‍\p{Extended_Pictographic}️?)* ?/gu, "")
    .replace(/[️⃣]/g, "");
}
