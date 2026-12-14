/** The connection scopes sequence numbers. Each page restores its local
 * archive once, independently of the server's ordered replay. */
let session = '';
let claimed = false;

export function setChatSession(id: string): void {
  session = id;
}

export function chatSession(): string {
  return session;
}

/** A chat that docks again remounts, with its lines still on the page. */
export function claimLogLoad(): boolean {
  if (claimed) return false;
  claimed = true;
  return true;
}
