import { describe, expect, it } from "vitest";
import { isControlTarget, isDialogOpen, isEditableTarget } from "./keyboardGuards";

describe("isEditableTarget", () => {
  it("matches inputs, textareas, selects and contenteditable", () => {
    for (const el of [
      document.createElement("input"),
      document.createElement("textarea"),
      document.createElement("select"),
    ]) {
      expect(isEditableTarget(el)).toBe(true);
    }
    const editable = document.createElement("div");
    editable.contentEditable = "true";
    expect(isEditableTarget(editable)).toBe(true);
  });

  it("matches descendants of an editable field via closest()", () => {
    const field = document.createElement("div");
    field.setAttribute("contenteditable", "");
    const child = document.createElement("span");
    field.append(child);
    document.body.append(field);
    expect(isEditableTarget(child)).toBe(true);
    field.remove();
  });

  it("rejects plain elements, body and non-element targets", () => {
    expect(isEditableTarget(document.createElement("div"))).toBe(false);
    expect(isEditableTarget(document.body)).toBe(false);
    expect(isEditableTarget(null)).toBe(false);
    expect(isEditableTarget(window)).toBe(false);
  });
});

describe("isControlTarget", () => {
  it("matches buttons, links and control roles", () => {
    expect(isControlTarget(document.createElement("button"))).toBe(true);
    const link = document.createElement("a");
    link.href = "#";
    expect(isControlTarget(link)).toBe(true);
    const roleButton = document.createElement("div");
    roleButton.setAttribute("role", "button");
    expect(isControlTarget(roleButton)).toBe(true);
    const slider = document.createElement("div");
    slider.setAttribute("role", "slider");
    expect(isControlTarget(slider)).toBe(true);
  });

  it("includes editable targets", () => {
    expect(isControlTarget(document.createElement("input"))).toBe(true);
  });

  it("rejects plain elements and non-element targets", () => {
    expect(isControlTarget(document.createElement("div"))).toBe(false);
    expect(isControlTarget(document.body)).toBe(false);
    expect(isControlTarget(null)).toBe(false);
  });
});

describe("isDialogOpen", () => {
  it("is false with no modal dialog in the document", () => {
    document.body.innerHTML = "";
    expect(isDialogOpen()).toBe(false);
  });

  it("is true when a [role=dialog][aria-modal=true] element exists", () => {
    document.body.innerHTML = `<div role="dialog" aria-modal="true"></div>`;
    expect(isDialogOpen()).toBe(true);
    document.body.innerHTML = "";
  });

  it("ignores non-modal dialogs", () => {
    document.body.innerHTML = `<div role="dialog"></div>`;
    expect(isDialogOpen()).toBe(false);
    document.body.innerHTML = "";
  });
});
