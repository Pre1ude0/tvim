// :shot on a Mac: reads the runs tvim wrote, sets them in the first monospaced font the Mac has,
// draws them on a rounded card at twice the size for sharp screens, and puts the picture on the
// clipboard
ObjC.import('Foundation');
ObjC.import('AppKit');
const SIZE = 14, PAD = 28, SCALE = 2;
const COLORS = {};
function color(hex) {
  if (hex in COLORS) return COLORS[hex];
  const n = parseInt(hex, 16);
  return COLORS[hex] = $.NSColor.colorWithSRGBRedGreenBlueAlpha((n >> 16 & 255) / 255, (n >> 8 & 255) / 255, (n & 255) / 255, 1);
}
function plainFont() {
  for (const name of ['JetBrainsMono-Regular', 'SFMono-Regular', 'Menlo-Regular']) {
    const f = $.NSFont.fontWithNameSize(name, SIZE);
    if (!f.isNil()) return f;
  }
  return $.NSFont.monospacedSystemFontOfSizeWeight(SIZE, 0);
}
function run(argv) {
  const spec = $.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, null).js;
  const plain = plainFont();
  const fonts = { '': plain };
  const manager = $.NSFontManager.sharedFontManager;
  const fontFor = look => {
    const key = look.replace('u', '');
    if (!(key in fonts)) {
      let f = plain;
      if (key.includes('b')) f = manager.convertFontToHaveTrait(f, $.NSBoldFontMask);
      if (key.includes('i')) f = manager.convertFontToHaveTrait(f, $.NSItalicFontMask);
      fonts[key] = f;
    }
    return fonts[key];
  };
  let all = '';
  const runs = [];
  spec.split('\n').forEach((line, i) => {
    if (i > 0) all += '\n';
    for (const r of line.split('\x1e')) {
      if (!r) continue;
      const [hex, look, text] = r.split('\x1f');
      runs.push([all.length, text.length, hex, look]);
      all += text;
    }
  });
  const text = $.NSMutableAttributedString.new;
  text.replaceCharactersInRangeWithString($.NSMakeRange(0, 0), $(all));
  const whole = $.NSMakeRange(0, text.length);
  const lines = $.NSMutableParagraphStyle.new;
  lines.lineHeightMultiple = 1.3;
  text.addAttributeValueRange($.NSFontAttributeName, plain, whole);
  text.addAttributeValueRange($.NSForegroundColorAttributeName, color(argv[2]), whole);
  text.addAttributeValueRange($.NSParagraphStyleAttributeName, lines, whole);
  for (const [at, length, hex, look] of runs) {
    const range = $.NSMakeRange(at, length);
    text.addAttributeValueRange($.NSForegroundColorAttributeName, color(hex), range);
    if (look) text.addAttributeValueRange($.NSFontAttributeName, fontFor(look), range);
    if (look.includes('u')) text.addAttributeValueRange($.NSUnderlineStyleAttributeName, $(1), range);
  }
  const [r, g, b] = argv[1].split(' ').map(n => n / 255);
  const w = Math.ceil(text.size.width) + PAD * 2, h = Math.ceil(text.size.height) + PAD * 2;
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
    null, w * SCALE, h * SCALE, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
  rep.size = $.NSMakeSize(w, h);
  $.NSGraphicsContext.saveGraphicsState;
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
  $.NSColor.colorWithSRGBRedGreenBlueAlpha(r, g, b, 1).setFill;
  $.NSBezierPath.bezierPathWithRoundedRectXRadiusYRadius($.NSMakeRect(0, 0, w, h), 14, 14).fill;
  text.drawAtPoint($.NSMakePoint(PAD, PAD));
  $.NSGraphicsContext.restoreGraphicsState;
  // as it is, not squeezed into a PNG: the clipboard makes a PNG of it for whatever asks
  const board = $.NSPasteboard.generalPasteboard;
  board.clearContents;
  if (!board.setDataForType(rep.TIFFRepresentation, $.NSPasteboardTypeTIFF)) throw new Error('the clipboard said no');
}
