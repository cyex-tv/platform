import { describe, expect, it } from 'vitest';
import {
  addShape,
  boomerangFrames,
  canvasSize,
  createDoc,
  deleteShape,
  detachShape,
  duplicateShape,
  frameTransform,
  paintBounds,
  reorderShape,
  setShapeFrames,
  shapeAngle,
  turnFrames,
  turnShape,
  updateShape,
  cropNoWider,
  deleteFrames,
  duplicateFrames,
  fitTo,
  flipH,
  outSize,
  resize,
  resizeKeep,
  rotateCw,
  setCrop,
  shapeBounds,
  shapesOn,
  trim,
  type Shape,
} from './model';
import { History } from './history';
import { FLIP_H, ROT_CW, apply, dragBox, middle, turnAbout } from './geometry';

const line = (pts: number[], frames: number[] | null = null): Omit<Shape, 'id'> => ({
  kind: 'line',
  pts,
  color: '#fff',
  fill: '#000',
  width: 2,
  filled: false,
  outlined: true,
  frames,
});

describe('document', () => {
  it('starts as the source, one frame per picture', () => {
    const d = createDoc(200, 100, [40, 40, 40]);
    expect(outSize(d)).toEqual({ w: 200, h: 100 });
    expect(d.frames.map((f) => f.src)).toEqual([0, 1, 2]);
  });

  it('turns the crop, the output and the drawings with the picture', () => {
    let d = createDoc(200, 100, [0]);
    d = setCrop(d, { x: 150, y: 0, w: 50, h: 20 });
    d = resize(d, 100, 40);
    d = addShape(d, line([190, 10, 199, 10])).doc;
    const r = rotateCw(d);
    expect(canvasSize(r)).toEqual({ w: 100, h: 200 });
    expect(r.crop).toEqual({ x: 80, y: 150, w: 20, h: 50 });
    expect(outSize(r)).toEqual({ w: 40, h: 100 });
    expect(r.shapes[0].pts).toEqual([90, 190, 90, 199]);
    // four turns: back where it started
    expect(rotateCw(rotateCw(rotateCw(r)))).toMatchObject({ crop: d.crop, sx: d.sx, sy: d.sy });
  });

  it('mirrors drawings', () => {
    const d = addShape(createDoc(100, 50, [0]), line([10, 5, 20, 5])).doc;
    expect(flipH(d).shapes[0].pts).toEqual([90, 5, 80, 5]);
  });

  it('resizes keeping the shape, stretches, and fits', () => {
    const d = createDoc(400, 100, [0]);
    expect(outSize(resizeKeep(d, 200))).toEqual({ w: 200, h: 50 });
    expect(outSize(resize(d, 100, 100))).toEqual({ w: 100, h: 100 });
    expect(outSize(fitTo(createDoc(3000, 1999, [0]), 1000))).toEqual({ w: 1000, h: 666 });
    expect(outSize(fitTo(createDoc(999, 3001, [0]), 1000)).h).toBe(1000);
    // a stretched output stays stretched in proportion
    expect(outSize(resizeKeep(resize(d, 400, 200), 200))).toEqual({ w: 200, h: 100 });
  });

  it('crops to no wider than 4:1, in the middle', () => {
    const d = cropNoWider(createDoc(1000, 100, [0]), 4);
    expect(d.crop).toEqual({ x: 300, y: 0, w: 400, h: 100 });
    expect(cropNoWider(createDoc(300, 100, [0]), 4).crop.w).toBe(300);
  });

  it('deletes, duplicates and trims frames, with their own drawings', () => {
    let d = createDoc(10, 10, [10, 20, 30, 40]);
    d = addShape(d, line([0, 0, 1, 1], [d.frames[1].id])).doc;
    d = addShape(d, line([0, 0, 1, 1])).doc;
    const dup = duplicateFrames(d, [1]);
    expect(dup.frames.map((f) => f.delay)).toEqual([10, 20, 20, 30, 40]);
    expect(shapesOn(dup, dup.frames[2].id)).toHaveLength(2);
    const del = deleteFrames(d, [1]);
    expect(del.frames).toHaveLength(3);
    expect(del.shapes).toHaveLength(1);
    expect(deleteFrames(createDoc(1, 1, [0]), [0]).frames).toHaveLength(1);
    expect(trim(d, 1, 2).frames.map((f) => f.delay)).toEqual([20, 30]);
  });

  it('boomerangs with new frame ids', () => {
    const d = boomerangFrames(createDoc(1, 1, [1, 2, 3]));
    expect(d.frames.map((f) => f.delay)).toEqual([1, 2, 3, 2]);
    expect(new Set(d.frames.map((f) => f.id)).size).toBe(4);
  });

  it('measures a drawing', () => {
    expect(shapeBounds({ ...line([5, 9, 1, 3]), id: 1 })).toEqual({ x: 1, y: 3, w: 4, h: 6 });
  });
});

describe('drawings on some frames', () => {
  const three = () => addShape(createDoc(100, 50, [10, 10, 10]), line([0, 0, 10, 0]));

  it('splits a drawing when an edit covers only some of its frames', () => {
    const { doc, id } = three();
    const at = detachShape(doc, id, [2]);
    expect(at.id).not.toBe(id);
    expect(at.doc.shapes.map((s) => s.frames)).toEqual([[1, 3], [2]]);
    const moved = updateShape(at.doc, at.id, { color: '#f00' });
    expect(shapesOn(moved, 1)[0].color).toBe('#fff');
    expect(shapesOn(moved, 2).map((s) => s.color)).toEqual(['#f00']);
    // Every frame, or all of the frames it is on: nothing to split.
    expect(detachShape(doc, id, null).doc).toBe(doc);
    expect(detachShape(doc, id, [1, 2, 3]).doc).toBe(doc);
    expect(detachShape(moved, at.id, [2, 3]).id).toBe(at.id);
  });

  it('deletes a drawing from some frames or altogether', () => {
    const { doc, id } = three();
    expect(deleteShape(doc, id, [2]).shapes.map((s) => s.frames)).toEqual([[1, 3]]);
    expect(deleteShape(doc, id).shapes).toEqual([]);
  });

  it('keeps drawings with their frames when frames are copied, dropped or looped back', () => {
    const { doc, id } = three();
    const some = setShapeFrames(doc, id, [2, 3]);
    expect(setShapeFrames(doc, id, [1, 2, 3]).shapes[0].frames).toBeNull();
    const dup = duplicateFrames(some, [1]);
    expect(dup.shapes[0].frames).toEqual([2, 3, dup.frames[2].id]);
    expect(deleteFrames(some, [1]).shapes[0].frames).toEqual([3]);
    expect(deleteFrames(some, [1, 2]).shapes).toEqual([]);
    const back = boomerangFrames(some);
    expect(shapesOn(back, back.frames[3].id)).toHaveLength(1);
  });

  it('reorders past the next drawing that shares a frame, and duplicates on top', () => {
    let d = createDoc(100, 50, [10, 10]);
    d = addShape(d, line([0, 0, 1, 1], [1])).doc;
    d = addShape(d, line([0, 0, 1, 1], [2])).doc;
    d = addShape(d, line([0, 0, 1, 1], [1])).doc;
    const [a, b, c] = d.shapes.map((s) => s.id);
    expect(reorderShape(d, a, 1).shapes.map((s) => s.id)).toEqual([b, c, a]);
    expect(reorderShape(d, b, 1)).toBe(d);
    const two = duplicateShape(d, a, 5);
    expect(two.doc.shapes.map((s) => s.id)).toEqual([a, two.id, b, c]);
    expect(two.doc.shapes[1].pts).toEqual([5, 5, 6, 6]);
  });
});

describe('turning', () => {
  const box = (rot: number): Omit<Shape, 'id'> => ({ ...line([10, 10, 20, 10]), kind: 'rect', rot });

  it('turns drawings, and mirrors their angle with the picture', () => {
    const d = addShape(createDoc(100, 50, [0]), box(30)).doc;
    expect(flipH(d).shapes[0].rot).toBe(-30);
    expect(rotateCw(d).shapes[0].rot).toBe(30);
    expect(turnShape({ ...box(0), id: 1 }, 270).rot).toBe(-90);
    const l = turnShape({ ...line([0, 10, 20, 10]), id: 1 }, 90);
    expect(l.pts.map(Math.round)).toEqual([10, 0, 10, 20]);
    expect(Math.round(shapeAngle(l))).toBe(90);
  });

  it('keeps the far corner in place when a turned box is resized', () => {
    const r = { x: 10, y: 20, w: 40, h: 20 };
    const next = dragBox(r, 30, 'se', 7, 9, false);
    const nw = (b: typeof r) => turnAbout(b.x, b.y, ...middle(b), 30);
    expect(nw(next)[0]).toBeCloseTo(nw(r)[0]);
    expect(nw(next)[1]).toBeCloseTo(nw(r)[1]);
    expect(next.w).not.toBeCloseTo(40);
    const locked = dragBox(r, 0, 'e', 40, 0, true);
    expect(locked).toEqual({ x: 10, y: 10, w: 80, h: 40 });
    expect(dragBox(r, 0, 'e', -500, 0, false).w).toBe(1);
  });

  it('turns one frame’s picture about the middle, also after the whole canvas turns', () => {
    const d = turnFrames(createDoc(100, 50, [10, 10]), FLIP_H, [1]);
    expect(d.frames[0].turn).toBeUndefined();
    expect(apply(frameTransform(d, d.frames[1]), 0, 0)).toEqual([100, 0]);
    // Mirrored twice: as it was.
    expect(turnFrames(d, FLIP_H, [1]).frames[1].turn).toBeUndefined();
    const r = rotateCw(d);
    // The mirrored picture's own corner lands where turning the mirrored picture puts it.
    expect(apply(frameTransform(r, r.frames[1]), 0, 0)).toEqual([50, 100]);
    expect(apply(frameTransform(turnFrames(createDoc(100, 50, [0]), ROT_CW, [0]), { id: 1, src: 0, delay: 0, turn: ROT_CW }), 50, 25)).toEqual([50, 25]);
  });

  it('knows how far a soft, turned drawing paints', () => {
    const b = paintBounds({ ...box(90), id: 1, width: 4, soft: 10 });
    expect([b.x, b.y, b.w, b.h].map(Math.round)).toEqual([-8, -18, 56, 66]);
  });
});

describe('history', () => {
  it('undoes and redoes every step, and a new step clears redo', () => {
    const h = new History(0);
    h.push(1, 'One');
    h.push(2, 'Two');
    expect(h.undoLabel).toBe('Two');
    expect(h.undo()).toBe(1);
    expect(h.redoLabel).toBe('Two');
    expect(h.redo()).toBe(2);
    h.undo();
    h.push(3, 'Three');
    expect(h.canRedo).toBe(false);
    expect(h.undo()).toBe(1);
    expect(h.undo()).toBe(0);
    expect(h.canUndo).toBe(false);
    expect(h.undo()).toBe(0);
  });

  it('skips a step that changes nothing and keeps at most `limit`', () => {
    const h = new History(0, 3);
    h.push(0, 'Nothing');
    expect(h.depth).toBe(0);
    for (let i = 1; i <= 5; i++) h.push(i, `S${i}`);
    expect(h.depth).toBe(3);
    h.undo();
    h.undo();
    h.undo();
    expect(h.now).toBe(2);
  });
});
