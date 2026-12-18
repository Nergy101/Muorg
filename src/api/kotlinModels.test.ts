import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

const ROOT = process.cwd();
const GENERATOR = join(ROOT, "scripts/generate-kotlin-models.mjs");
const temporaryDirectories: string[] = [];

afterEach(() => {
  while (temporaryDirectories.length > 0) {
    rmSync(temporaryDirectories.pop()!, { recursive: true, force: true });
  }
});

function generate(schemas: Record<string, unknown>): string {
  const directory = mkdtempSync(join(tmpdir(), "muorg-kotlin-models-"));
  temporaryDirectories.push(directory);
  const spec = join(directory, "openapi.json");
  const output = join(directory, "ApiSchema.kt");
  writeFileSync(spec, JSON.stringify({ components: { schemas } }));
  execFileSync(process.execPath, [GENERATOR, spec, output], { stdio: "pipe" });
  return readFileSync(output, "utf8");
}

describe("Kotlin model generation", () => {
  it("preserves typed additionalProperties map values", () => {
    const output = generate({
      DuplicateFieldChoice: { type: "string", enum: ["keeper", "duplicate"] },
      DuplicateResolveBody: {
        type: "object",
        properties: {
          field_choices: {
            type: "object",
            additionalProperties: { $ref: "#/components/schemas/DuplicateFieldChoice" },
          },
        },
      },
    });

    expect(output).toContain("val fieldChoices: Map<String, DuplicateFieldChoice>? = null");
    expect(output).not.toContain("Any?");
  });

  it("uses JsonElement for free-form JSON instead of an unserializable Any", () => {
    const output = generate({
      FreeForm: {
        type: "object",
        properties: {
          map: { type: "object" },
          value: {},
        },
        required: ["map", "value"],
      },
    });

    expect(output).toContain("val map: Map<String, kotlinx.serialization.json.JsonElement>");
    expect(output).toContain("val value: kotlinx.serialization.json.JsonElement? = null");
    expect(output).not.toContain("Any?");
  });
});
