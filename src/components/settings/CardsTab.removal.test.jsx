import React from "react";
import { render, screen, fireEvent, waitFor, cleanup, act } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import CardsTab from "./CardsTab";
import { ToastContainer } from "../Toast";
import { useAppToasts } from "../../hooks/useAppToasts";
import { invoke } from "../../utils/tauri";

vi.mock("../../utils/tauri", () => ({
  invoke: vi.fn(),
}));

function TestHarness() {
  const { toasts, removeToast } = useAppToasts();
  return (
    <>
      <CardsTab />
      <ToastContainer toasts={toasts} onCloseToast={removeToast} />
    </>
  );
}

function makeSeedConcepts() {
  return [
    {
      concept_id: "c1",
      concept_title: "Rasenshuriken Steps",
      tags: ["AI"],
      source_title: "Memory Palace · AI",
      source_url: null,
      is_starred: false,
      is_archived: false,
      variants: [
        {
          variant_id: "v1",
          concept_id: "c1",
          difficulty_level: "Palace",
          scenario_prose: "Trigger One",
          hint: "Flash One",
          target_answer_prose: "Move One",
          common_trap: "",
          explanation: "",
          due_date: "2026-12-08T10:00:00Z",
          stability: 0,
          difficulty: 0,
          elapsed_days: 0,
          scheduled_days: 0,
          reps: 0,
          lapses: 0,
          state: 0,
          last_review: null,
          is_archived: false,
        },
        {
          variant_id: "v2",
          concept_id: "c1",
          difficulty_level: "Palace",
          scenario_prose: "Trigger Two",
          hint: "Flash Two",
          target_answer_prose: "Move Two",
          common_trap: "",
          explanation: "",
          due_date: "2026-12-08T10:00:00Z",
          stability: 0,
          difficulty: 0,
          elapsed_days: 0,
          scheduled_days: 0,
          reps: 0,
          lapses: 0,
          state: 0,
          last_review: null,
          is_archived: false,
        },
      ],
    },
    {
      concept_id: "c2",
      concept_title: "Second Topic",
      tags: ["Rust"],
      source_title: "Rust Book",
      source_url: null,
      is_starred: false,
      is_archived: false,
      variants: [
        {
          variant_id: "v3",
          concept_id: "c2",
          difficulty_level: "Beginner",
          scenario_prose: "Trigger Three",
          hint: "Flash Three",
          target_answer_prose: "Move Three",
          common_trap: "",
          explanation: "",
          due_date: "2026-12-08T10:00:00Z",
          stability: 0,
          difficulty: 0,
          elapsed_days: 0,
          scheduled_days: 0,
          reps: 0,
          lapses: 0,
          state: 0,
          last_review: null,
          is_archived: false,
        },
      ],
    },
  ];
}

function createStatefulBackend(initialConcepts, overrides = {}) {
  let store = structuredClone(initialConcepts);

  return {
    getStore: () => store,
    handler: async (cmd, args) => {
      if (overrides[cmd]) {
        const custom = await overrides[cmd](cmd, args, store);
        if (custom !== undefined) return custom;
      }

      if (cmd === "get_recall_concepts") {
        return store
          .filter((c) => !c.is_archived)
          .map((c) => ({ ...c, variants: c.variants.filter((v) => !v.is_archived) }))
          .filter((c) => c.variants.length > 0);
      }
      if (cmd === "get_archived_recall_concepts") {
        return store
          .filter((c) => c.is_archived || c.variants.some((v) => v.is_archived))
          .map((c) => ({
            ...c,
            variants: c.variants.filter((v) => c.is_archived || v.is_archived),
          }));
      }
      if (cmd === "get_all_recall_variants") {
        return store
          .filter((c) => !c.is_archived)
          .flatMap((c) =>
            c.variants
              .filter((v) => !v.is_archived)
              .map((v) => ({
                ...v,
                concept_title: c.concept_title,
                srs_due_date: v.due_date,
                srs_state: v.state,
              }))
          );
      }
      if (cmd === "set_variant_archived") {
        store = store.map((c) => ({
          ...c,
          is_archived: args.isArchived ? c.is_archived : false,
          variants: c.variants.map((v) =>
            v.variant_id === args.variantId ? { ...v, is_archived: args.isArchived } : v
          ),
        }));
        return null;
      }
      if (cmd === "set_concept_archived") {
        store = store.map((c) =>
          c.concept_id === args.conceptId
            ? {
                ...c,
                is_archived: args.isArchived,
                variants: c.variants.map((v) => ({ ...v, is_archived: args.isArchived })),
              }
            : c
        );
        return null;
      }
      if (cmd === "set_source_archived") {
        store = store.map((c) =>
          (c.source_title || null) === args.sourceTitle
            ? {
                ...c,
                is_archived: args.isArchived,
                variants: c.variants.map((v) => ({ ...v, is_archived: args.isArchived })),
              }
            : c
        );
        return null;
      }
      return null;
    },
  };
}

describe("CardsTab removal, undo, rollback, and race handling", () => {
  beforeEach(() => {
    vi.stubGlobal("requestAnimationFrame", (cb) => {
      cb();
      return 0;
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.clearAllMocks();
    cleanup();
  });

  it("optimistically removes a card, shows Undo toast, and restores on Undo", async () => {
    let resolveArchive;
    const backend = createStatefulBackend(makeSeedConcepts(), {
      set_variant_archived: async (_cmd, args) => {
        if (args.isArchived) {
          await new Promise((r) => {
            resolveArchive = r;
          });
        }
        return undefined;
      },
    });
    invoke.mockImplementation(backend.handler);

    render(<TestHarness />);
    await waitFor(() => expect(screen.getByText("Memory Palace · AI")).toBeDefined());

    fireEvent.doubleClick(screen.getByText("Memory Palace · AI"));
    fireEvent.click(screen.getByText("Rasenshuriken Steps"));
    expect(screen.getByText("Trigger One")).toBeDefined();

    const archiveBtns = screen.getAllByTitle("Archive Card");
    fireEvent.click(archiveBtns[0]);

    // Optimistically removed BEFORE invoke resolves
    expect(screen.queryByText("Trigger One")).toBeNull();
    expect(screen.getByText("Trigger Two")).toBeDefined();

    await act(async () => {
      resolveArchive();
    });

    await waitFor(() => expect(screen.getByText("Card archived.")).toBeDefined());
    fireEvent.click(screen.getByRole("button", { name: "Undo" }));

    await waitFor(() => expect(screen.getByText("Trigger One")).toBeDefined());
  });

  it("rolls back optimistic removal when the backend request fails", async () => {
    const backend = createStatefulBackend(makeSeedConcepts(), {
      set_variant_archived: async () => {
        throw new Error("SQLite busy");
      },
    });
    invoke.mockImplementation(backend.handler);

    render(<TestHarness />);
    await waitFor(() => expect(screen.getByText("Memory Palace · AI")).toBeDefined());

    fireEvent.doubleClick(screen.getByText("Memory Palace · AI"));
    fireEvent.click(screen.getByText("Rasenshuriken Steps"));

    const archiveBtns = screen.getAllByTitle("Archive Card");
    fireEvent.click(archiveBtns[0]);

    // Rolled back once rejection settles
    await waitFor(() => expect(screen.getByText(/Failed to archive card/)).toBeDefined());
    expect(screen.getByText("Trigger One")).toBeDefined();
    expect(screen.getByText("Trigger Two")).toBeDefined();
  });

  it("handles rapid multi-delete race conditions where one succeeds and one fails", async () => {
    let resolveV1;
    let rejectV2;
    const backend = createStatefulBackend(makeSeedConcepts(), {
      set_variant_archived: async (cmd, args) => {
        if (args.variantId === "v1") {
          await new Promise((r) => {
            resolveV1 = r;
          });
          return undefined;
        }
        if (args.variantId === "v2") {
          await new Promise((_, rej) => {
            rejectV2 = rej;
          });
        }
        return undefined;
      },
    });
    invoke.mockImplementation(backend.handler);

    render(<TestHarness />);
    await waitFor(() => expect(screen.getByText("Memory Palace · AI")).toBeDefined());

    fireEvent.doubleClick(screen.getByText("Memory Palace · AI"));
    fireEvent.click(screen.getByText("Rasenshuriken Steps"));

    // Rapidly archive v1 then v2 before either resolves
    fireEvent.click(screen.getAllByTitle("Archive Card")[0]);
    fireEvent.click(screen.getAllByTitle("Archive Card")[0]);

    expect(screen.queryByText("Trigger One")).toBeNull();
    expect(screen.queryByText("Trigger Two")).toBeNull();

    // v2 fails first, v1 succeeds second
    await act(async () => {
      rejectV2(new Error("Network error"));
    });
    await act(async () => {
      resolveV1();
    });

    // Only v2 is rolled back; v1 remains archived with zero orphaned state
    await waitFor(() => expect(screen.getByText("Trigger Two")).toBeDefined());
    expect(screen.queryByText("Trigger One")).toBeNull();
  });

  it("manages keyboard focus and transitions out of empty selected source", async () => {
    const backend = createStatefulBackend(makeSeedConcepts());
    invoke.mockImplementation(backend.handler);

    render(<TestHarness />);
    await waitFor(() => expect(screen.getByText("Memory Palace · AI")).toBeDefined());

    // Enter Memory Palace · AI (which has 1 topic) and archive that topic
    fireEvent.doubleClick(screen.getByText("Memory Palace · AI"));
    const topicArchiveBtn = screen.getByTitle("Archive Topic");
    topicArchiveBtn.focus();
    fireEvent.click(topicArchiveBtn);

    // Selected source had 0 topics left -> transitions back to Sources view showing Rust Book
    await waitFor(() => expect(screen.getByText("Rust Book")).toBeDefined());
    expect(screen.queryByText("Back to Sources")).toBeNull();
    expect(document.activeElement).not.toBe(document.body);
  });

  it("moves focus to next row in CardBrowser when archiving a row", async () => {
    const backend = createStatefulBackend(makeSeedConcepts());
    invoke.mockImplementation(backend.handler);

    render(<TestHarness />);
    await waitFor(() => expect(screen.getByText("Memory Palace · AI")).toBeDefined());

    fireEvent.click(screen.getByRole("button", { name: "Browser View" }));
    await waitFor(() => expect(screen.getByText("Trigger One")).toBeDefined());

    const rowButtons = screen.getAllByTitle("Archive Card");
    rowButtons[0].focus();
    fireEvent.click(rowButtons[0]);

    await waitFor(() => expect(screen.queryByText("Trigger One")).toBeNull());
    const remainingButtons = screen.getAllByTitle("Archive Card");
    expect(document.activeElement).toBe(remainingButtons[0]);
  });
});
