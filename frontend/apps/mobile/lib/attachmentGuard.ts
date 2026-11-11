// CR-2-07: upload-target isolation. An upload started for application A must
// never attach its media id to application B after a switch.
export interface Capture {
  gen: number;
  targetId: string;
  opId: number;
}
/// True only when the upload's session generation, selected application and
/// operation id all still match what was captured at upload start.
export const attachmentIsCurrent = (c: Capture, now: Capture) =>
  c.gen === now.gen && c.targetId === now.targetId && c.opId === now.opId;
