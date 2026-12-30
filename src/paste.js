// What a paste holds that isn't text: the files, or else the picture, written to `to`.
ObjC.import("AppKit");
function run([to, name]) {
  const board = name ? $.NSPasteboard.pasteboardWithName(name) : $.NSPasteboard.generalPasteboard;
  const files = ObjC.unwrap(board.pasteboardItems || $([])).map((item) => ObjC.unwrap(item.stringForType("public.file-url"))).filter(Boolean);
  if (files.length) return files.map((url) => ObjC.unwrap($.NSURL.URLWithString(url).path)).join("\0");
  let data = board.dataForType("public.png");
  if (data.isNil()) {
    const tiff = board.dataForType("public.tiff");
    if (tiff.isNil()) return "";
    data = $.NSBitmapImageRep.imageRepWithData(tiff).representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $());
  }
  return data.writeToFileAtomically(to, true) ? to : "";
}
