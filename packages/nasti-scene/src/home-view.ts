/**
 * How the home archive is seen and handled. The desktop's values are the approved ones (design §3,
 * decision D5); the phone sees the same archive closer, from a little higher, with wider gaps and
 * larger labels (decision D29). Nothing but these values differs between the two.
 */
export interface HomeView {
  /** Camera direction in degrees. */
  yaw: number;
  elevation: number;
  /** Where the selected cassette sits, as a share of the width and height. */
  focusX: number;
  focusY: number;
  /** Model units from the top to the bottom edge, for a window of this shape. */
  span(aspect: number): number;
  fogDepth: number;
  /** Extra space between cassettes, over the detail view's. */
  gap: number;
  label: LabelStyle;
  drag: DragStyle;
}

export interface LabelStyle {
  /** Height of a flat and of a raised label, as a share of the label panel. */
  flat: number;
  raised: number;
  /** Leave out what the thickness of the cassette in front hides: the whole label stays visible. */
  clearOfFront: boolean;
  /** Type sizes in the 512 × 96 tile, and the raised label's two lines from its top. */
  title: number;
  artist: number;
  raisedTitle: number;
  raisedNote: number;
  raisedTitleAt: number;
  raisedNoteAt: number;
}

export interface DragStyle {
  /**
   * Off: a drag moves freely over playlists and tracks, as with a mouse. On: it follows the axis it
   * starts along, and across the playlists it turns one page, to the track that playlist was left at.
   */
  pages: boolean;
}

export const desktopView: HomeView = {
  yaw: 59, elevation: 19, focusX: .41, focusY: .53,
  span: aspect => 8.15 * Math.max(1, (16 / 9) / aspect),
  fogDepth: 30, gap: .18,
  label: { flat: .54, raised: 1.06, clearOfFront: false, title: 31, artist: 25, raisedTitle: 33, raisedNote: 23, raisedTitleAt: .35, raisedNoteAt: .71 },
  drag: { pages: false },
};

export const phoneView: HomeView = {
  yaw: 59, elevation: 25, focusX: .45, focusY: .42,
  span: aspect => 4.4 / aspect,
  fogDepth: 30, gap: .45,
  label: { flat: .82, raised: 1.2, clearOfFront: true, title: 40, artist: 31, raisedTitle: 38, raisedNote: 26, raisedTitleAt: .31, raisedNoteAt: .77 },
  drag: { pages: true },
};

/** Where the extracted cassette rests on the detail page: its width as a share of the window's, and its centre. */
export interface DetailFrame { width: number; x: number; y: number }
