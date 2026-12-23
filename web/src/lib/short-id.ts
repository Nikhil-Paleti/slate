// A task's short id: 8 random characters, like `7k3m9x2q`, made with the
// task on the device that makes it. The same as the server's
// (core/src/short_id.rs): the digits and the letters but i, l, o and u, so
// no two look alike. core/testdata/short_ids.json tests both.

const ALPHABET = '0123456789abcdefghjkmnpqrstvwxyz';
/** How many characters an id has. */
export const SHORT_ID_LENGTH = 8;

/** The id for 5 random bytes, 5 bits to a character. */
export function encodeShortId(random: Uint8Array): string {
  // Past 32 bits, so not with bit operators.
  let bits = random.reduce((n, b) => n * 256 + b, 0);
  let id = '';
  for (let i = 0; i < SHORT_ID_LENGTH; i++) {
    id = ALPHABET[bits % 32]! + id;
    bits = Math.floor(bits / 32);
  }
  return id;
}

/** A new task's id. */
export function newShortId(): string {
  return encodeShortId(crypto.getRandomValues(new Uint8Array(5)));
}

/**
 * A whole id as slate writes it, however it was typed: in capitals, or with
 * o for 0 and i or l for 1. Null for anything that can't be an id.
 */
export function readShortId(given: string): string | null {
  const id = given.trim().toLowerCase().replaceAll('o', '0').replaceAll(/[il]/g, '1');
  return id.length === SHORT_ID_LENGTH && [...id].every((c) => ALPHABET.includes(c)) ? id : null;
}
