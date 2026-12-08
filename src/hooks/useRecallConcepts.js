import { useState, useEffect, useRef, useCallback } from "react";
import { invoke } from "../utils/tauri";
import { toast } from "../utils/toast";

function removeVariantFromConcepts(list, variantId) {
  let removed = null;
  const next = [];
  for (const c of list) {
    const idx = c.variants.findIndex((v) => v.variant_id === variantId);
    if (idx === -1) {
      next.push(c);
      continue;
    }
    removed = { concept: c, variant: c.variants[idx], index: idx };
    const remaining = c.variants.filter((v) => v.variant_id !== variantId);
    if (remaining.length > 0) {
      next.push({ ...c, variants: remaining });
    }
  }
  return { next, removed };
}

function restoreVariantToConcepts(list, removed) {
  if (!removed) return list;
  const { concept, variant, index } = removed;
  const exists = list.some((c) => c.concept_id === concept.concept_id);
  if (!exists) {
    return [...list, { ...concept, is_archived: false, variants: [{ ...variant, is_archived: false }] }];
  }
  return list.map((c) => {
    if (c.concept_id !== concept.concept_id) return c;
    if (c.variants.some((v) => v.variant_id === variant.variant_id)) return c;
    const variants = [...c.variants];
    variants.splice(Math.min(index, variants.length), 0, { ...variant, is_archived: false });
    return { ...c, variants };
  });
}

export default function useRecallConcepts() {
  const [concepts, setConcepts] = useState([]);
  const [archivedConcepts, setArchivedConcepts] = useState([]);

  const conceptsRef = useRef(concepts);
  conceptsRef.current = concepts;

  const loadSeqRef = useRef(0);
  const inFlightMutationsRef = useRef(0);

  const loadConcepts = useCallback(async () => {
    const seq = ++loadSeqRef.current;
    try {
      const [activeList, archivedList] = await Promise.all([
        invoke("get_recall_concepts"),
        invoke("get_archived_recall_concepts"),
      ]);
      // Discard stale responses if a newer load started or a mutation is still in flight
      if (seq !== loadSeqRef.current || inFlightMutationsRef.current > 0) {
        return;
      }
      setConcepts(activeList || []);
      setArchivedConcepts(archivedList || []);
    } catch (err) {
      if (seq === loadSeqRef.current) {
        console.error("Failed to load recall concepts", err);
        toast.error("Failed to load recall concepts.");
      }
    }
  }, []);

  useEffect(() => {
    loadConcepts();
  }, [loadConcepts]);

  const finishMutationAndSync = useCallback(async () => {
    inFlightMutationsRef.current = Math.max(0, inFlightMutationsRef.current - 1);
    if (inFlightMutationsRef.current === 0) {
      await loadConcepts();
    }
  }, [loadConcepts]);

  const handleImportJson = (file, onComplete) => {
    if (!file) return;

    const isMarkdown = /\.(md|markdown)$/i.test(file.name);
    const reader = new FileReader();
    reader.onload = async (event) => {
      try {
        const content = event.target.result;
        if (isMarkdown) {
          await invoke("import_recall_markdown", { markdownStr: content });
        } else {
          await invoke("import_recall_json", { jsonStr: content });
        }
        toast.success("Recall cards imported and merged successfully!");
        loadConcepts();
      } catch (err) {
        console.error("Import failed", err);
        toast.error("Import failed: " + err);
      } finally {
        if (onComplete) onComplete();
      }
    };
    reader.readAsText(file);
  };

  const handleExportJson = async () => {
    try {
      const data = await invoke("export_recall_json");
      const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `active_recall_export_${Date.now()}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      toast.success("Recall cards exported successfully!");
    } catch (err) {
      console.error("Export failed", err);
      toast.error("Export failed: " + err);
    }
  };

  const handleApplyRecallCards = async (jsonStr, onSuccess) => {
    try {
      await invoke("import_recall_json", { jsonStr });
      toast.success("Recall cards imported and merged successfully!");
      if (onSuccess) onSuccess();
      loadConcepts();
    } catch (err) {
      console.error("Import failed", err);
      toast.error("Import failed: " + err);
    }
  };

  const toggleConceptStar = async (conceptId, isStarred) => {
    try {
      await invoke("toggle_concept_star", { conceptId, isStarred });
      await loadConcepts();
      if (isStarred) {
        toast.success("Topic prioritized! Due cards from this topic will now be shown first.");
      }
    } catch (err) {
      console.error("Failed to toggle star", err);
      toast.error("Failed to update star state: " + err);
    }
  };

  const toggleSourceStar = async (sourceTitle, isStarred) => {
    try {
      await invoke("toggle_source_star", {
        sourceTitle: sourceTitle === "General / Uncategorized" ? null : sourceTitle,
        isStarred,
      });
      await loadConcepts();
      if (isStarred) {
        toast.success("Source prioritized! Due cards from these topics will now be shown first.");
      }
    } catch (err) {
      console.error("Failed to toggle source star", err);
      toast.error("Failed to update source star state: " + err);
    }
  };

  const restoreVariant = async (variantId) => {
    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_variant_archived", { variantId, isArchived: false });
      toast.success("Card restored.");
      return true;
    } catch (err) {
      toast.error("Failed to restore card: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const archiveVariant = async (variantId) => {
    let removed = null;
    setConcepts((prev) => {
      const res = removeVariantFromConcepts(prev, variantId);
      removed = res.removed;
      return res.next;
    });
    if (!removed) {
      const res = removeVariantFromConcepts(conceptsRef.current, variantId);
      removed = res.removed;
    }

    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_variant_archived", { variantId, isArchived: true });
      toast.info("Card archived.", {
        action: {
          label: "Undo",
          onClick: () => restoreVariant(variantId),
        },
      });
      return true;
    } catch (err) {
      setConcepts((prev) => restoreVariantToConcepts(prev, removed));
      toast.error("Failed to archive card: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const restoreConcept = async (conceptId) => {
    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_concept_archived", { conceptId, isArchived: false });
      toast.success("Topic restored.");
      return true;
    } catch (err) {
      toast.error("Failed to restore topic: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const archiveConcept = async (conceptId) => {
    const target = conceptsRef.current.find((c) => c.concept_id === conceptId) || null;
    setConcepts((prev) => prev.filter((c) => c.concept_id !== conceptId));

    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_concept_archived", { conceptId, isArchived: true });
      toast.info("Topic archived.", {
        action: {
          label: "Undo",
          onClick: () => restoreConcept(conceptId),
        },
      });
      return true;
    } catch (err) {
      if (target) {
        setConcepts((prev) =>
          prev.some((c) => c.concept_id === target.concept_id) ? prev : [...prev, target]
        );
      }
      toast.error("Failed to archive topic: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const restoreSource = async (sourceTitle) => {
    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_source_archived", {
        sourceTitle: sourceTitle === "General / Uncategorized" ? null : sourceTitle,
        isArchived: false,
      });
      toast.success("Source restored.");
      return true;
    } catch (err) {
      toast.error("Failed to restore source: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const archiveSource = async (sourceTitle) => {
    const normalized = sourceTitle === "General / Uncategorized" ? null : sourceTitle;
    const removedItems = conceptsRef.current.filter(
      (c) => (c.source_title || null) === normalized
    );
    setConcepts((prev) => prev.filter((c) => (c.source_title || null) !== normalized));

    inFlightMutationsRef.current += 1;
    try {
      await invoke("set_source_archived", { sourceTitle: normalized, isArchived: true });
      toast.info("Source archived.", {
        action: {
          label: "Undo",
          onClick: () => restoreSource(sourceTitle),
        },
      });
      return true;
    } catch (err) {
      if (removedItems.length > 0) {
        setConcepts((prev) => {
          const existingIds = new Set(prev.map((c) => c.concept_id));
          return [...prev, ...removedItems.filter((c) => !existingIds.has(c.concept_id))];
        });
      }
      toast.error("Failed to archive source: " + err);
      return false;
    } finally {
      await finishMutationAndSync();
    }
  };

  const deleteVariantPermanently = async (variantId) => {
    inFlightMutationsRef.current += 1;
    try {
      await invoke("delete_variant_permanently", { variantId });
      toast.success("Card permanently deleted.");
    } catch (err) {
      toast.error("Failed to delete card: " + err);
    } finally {
      await finishMutationAndSync();
    }
  };

  const deleteConceptPermanently = async (conceptId) => {
    inFlightMutationsRef.current += 1;
    try {
      await invoke("delete_concept_permanently", { conceptId });
      toast.success("Topic permanently deleted.");
    } catch (err) {
      toast.error("Failed to delete topic: " + err);
    } finally {
      await finishMutationAndSync();
    }
  };

  return {
    concepts,
    archivedConcepts,
    loadConcepts,
    handleImportJson,
    handleExportJson,
    handleApplyRecallCards,
    toggleConceptStar,
    toggleSourceStar,
    archiveVariant,
    restoreVariant,
    archiveConcept,
    restoreConcept,
    archiveSource,
    deleteVariantPermanently,
    deleteConceptPermanently,
  };
}
