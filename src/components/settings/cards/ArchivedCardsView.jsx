import React, { useState } from "react";
import styles from "../CardsTab.module.css";

export default function ArchivedCardsView({
  archivedConcepts,
  onRestoreConcept,
  onRestoreVariant,
  onDeleteConcept,
  onDeleteVariant,
}) {
  const [confirmKey, setConfirmKey] = useState(null);

  if (!archivedConcepts || archivedConcepts.length === 0) {
    return (
      <div className={styles["empty-state"]}>
        <p>Archive is empty. Archived cards and topics can be restored here anytime.</p>
      </div>
    );
  }

  const handleDeleteClick = (key, onConfirm) => {
    if (confirmKey === key) {
      setConfirmKey(null);
      onConfirm();
    } else {
      setConfirmKey(key);
    }
  };

  return (
    <div className={styles["archived-list"]}>
      {archivedConcepts.map((concept) => {
        const archivedVariants = concept.variants.filter((v) => concept.is_archived || v.is_archived);
        const cKey = `concept-${concept.concept_id}`;

        return (
          <div key={concept.concept_id} className={styles["archived-concept-card"]}>
            <div className={styles["archived-concept-header"]}>
              <div>
                <h4 className={styles["concept-title"]}>{concept.concept_title}</h4>
                <span className={styles["archived-meta"]}>
                  {concept.source_title || "General / Uncategorized"} · {archivedVariants.length}{" "}
                  {archivedVariants.length === 1 ? "card" : "cards"}
                </span>
              </div>
              <div className={styles["archived-actions"]}>
                {concept.is_archived && (
                  <>
                    <button
                      type="button"
                      className={styles["restore-btn"]}
                      onClick={() => onRestoreConcept(concept.concept_id)}
                    >
                      Restore Topic
                    </button>
                    <button
                      type="button"
                      className={`${styles["danger-btn"]} ${confirmKey === cKey ? styles["confirming"] : ""}`}
                      onClick={() => handleDeleteClick(cKey, () => onDeleteConcept(concept.concept_id))}
                    >
                      {confirmKey === cKey ? "Confirm Delete" : "Delete"}
                    </button>
                  </>
                )}
              </div>
            </div>

            <div className={styles["archived-variants"]}>
              {archivedVariants.map((variant) => {
                const vKey = `variant-${variant.variant_id}`;
                return (
                  <div key={variant.variant_id} className={styles["archived-variant-row"]}>
                    <span className={styles["archived-variant-prompt"]}>{variant.scenario_prose}</span>
                    <div className={styles["archived-actions"]}>
                      <button
                        type="button"
                        className={styles["restore-btn"]}
                        onClick={() => onRestoreVariant(variant.variant_id)}
                      >
                        Restore
                      </button>
                      <button
                        type="button"
                        className={`${styles["danger-btn"]} ${confirmKey === vKey ? styles["confirming"] : ""}`}
                        onClick={() => handleDeleteClick(vKey, () => onDeleteVariant(variant.variant_id))}
                      >
                        {confirmKey === vKey ? "Confirm" : "Delete"}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        );
      })}
    </div>
  );
}
