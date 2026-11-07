//! Clinical references, pharmacology safety checks, lab values, and medical documentation tools.
//!
//! Provides reference ranges for routine labs (CBC, BMP, CMP, Cardiac, Coagulation),
//! standard medical acronym lookups, high-risk drug interaction checks, and SOAP note validation.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabReference {
    pub name: String,
    pub panel: String,
    pub conventional_range: String,
    pub si_range: String,
    pub critical_alert: Option<String>,
    pub clinical_notes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrugInteractionAlert {
    pub drug_a: String,
    pub drug_b: String,
    pub severity: String, // "Contraindicated", "Major", "Moderate"
    pub mechanism: String,
    pub clinical_effect: String,
    pub management: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoapValidationResult {
    pub has_subjective: bool,
    pub has_objective: bool,
    pub has_assessment: bool,
    pub has_plan: bool,
    pub detected_vitals: Vec<String>,
    pub score_pct: usize,
    pub recommendations: Vec<String>,
}

/// Standard clinical laboratory reference database.
pub fn get_lab_references() -> &'static [LabReferenceStatic] {
    &[
        // CBC
        LabReferenceStatic {
            name: "Hemoglobin (Hgb)",
            panel: "CBC",
            conventional_range: "Male: 13.8 - 17.2 g/dL | Female: 12.1 - 15.1 g/dL",
            si_range: "Male: 138 - 172 g/L | Female: 121 - 151 g/L",
            critical_alert: Some("< 7.0 g/dL (transfusion threshold in stable patients) or > 20.0 g/dL"),
            clinical_notes: "Decreased in anemia, hemorrhage, hemolysis. Increased in polycythemia, chronic hypoxia.",
        },
        LabReferenceStatic {
            name: "Hematocrit (Hct)",
            panel: "CBC",
            conventional_range: "Male: 40.7% - 50.3% | Female: 36.1% - 44.3%",
            si_range: "Male: 0.41 - 0.50 | Female: 0.36 - 0.44",
            critical_alert: Some("< 21% or > 60%"),
            clinical_notes: "Roughly 3x hemoglobin. High in hemoconcentration/dehydration.",
        },
        LabReferenceStatic {
            name: "White Blood Cells (WBC)",
            panel: "CBC",
            conventional_range: "4.5 - 11.0 × 10³/µL",
            si_range: "4.5 - 11.0 × 10⁹/L",
            critical_alert: Some("< 2.0 × 10³/µL (neutropenic risk) or > 30.0 × 10³/µL (leukemoid / sepsis)"),
            clinical_notes: "Elevated in infection, inflammation, stress, leukemia. Decreased in marrow suppression.",
        },
        LabReferenceStatic {
            name: "Platelets (Plt)",
            panel: "CBC",
            conventional_range: "150 - 450 × 10³/µL",
            si_range: "150 - 450 × 10⁹/L",
            critical_alert: Some("< 50 × 10³/µL (bleeding risk with trauma/procedures), < 10 × 10³/µL (spontaneous hemorrhage risk)"),
            clinical_notes: "Thrombocytopenia: ITP, TTP/HUS, DIC, HIT, cirrhosis. Thrombocytosis: reactive or myeloproliferative.",
        },

        // BMP / CMP
        LabReferenceStatic {
            name: "Sodium (Na)",
            panel: "BMP",
            conventional_range: "135 - 145 mEq/L",
            si_range: "135 - 145 mmol/L",
            critical_alert: Some("< 120 mEq/L (seizure / cerebral edema risk) or > 160 mEq/L"),
            clinical_notes: "Hyponatremia: assess volume status & serum osmolality. Caution: correct slowly (≤8 mEq/L per 24h) to avoid osmotic demyelination.",
        },
        LabReferenceStatic {
            name: "Potassium (K)",
            panel: "BMP",
            conventional_range: "3.5 - 5.0 mEq/L",
            si_range: "3.5 - 5.0 mmol/L",
            critical_alert: Some("< 2.8 mEq/L (ventricular arrhythmias) or > 6.0 mEq/L (peaked T waves, conduction arrest)"),
            clinical_notes: "Hyperkalemia: urgent ECG. Treat with calcium gluconate (cardiac stabilization), insulin+dextrose, albuterol, loop diuretics/binders.",
        },
        LabReferenceStatic {
            name: "Chloride (Cl)",
            panel: "BMP",
            conventional_range: "96 - 106 mEq/L",
            si_range: "96 - 106 mmol/L",
            critical_alert: Some("< 80 or > 120 mEq/L"),
            clinical_notes: "Key component in calculating serum anion gap: Na - (Cl + HCO3). Normal anion gap is 8-12 mEq/L.",
        },
        LabReferenceStatic {
            name: "Bicarbonate / CO2 total",
            panel: "BMP",
            conventional_range: "22 - 29 mEq/L",
            si_range: "22 - 29 mmol/L",
            critical_alert: Some("< 10 mEq/L (severe metabolic acidosis) or > 40 mEq/L"),
            clinical_notes: "Low in metabolic acidosis (MUDPILES / GOLDMARK) or respiratory alkalosis compensation.",
        },
        LabReferenceStatic {
            name: "Blood Urea Nitrogen (BUN)",
            panel: "BMP",
            conventional_range: "7 - 20 mg/dL",
            si_range: "2.5 - 7.1 mmol/L",
            critical_alert: Some("> 100 mg/dL (uremic symptoms, pericarditis indication for hemodialysis)"),
            clinical_notes: "BUN/Creatinine ratio > 20:1 suggests prerenal azotemia or GI bleeding.",
        },
        LabReferenceStatic {
            name: "Serum Creatinine (SCr)",
            panel: "BMP",
            conventional_range: "Male: 0.7 - 1.3 mg/dL | Female: 0.6 - 1.1 mg/dL",
            si_range: "Male: 62 - 115 µmol/L | Female: 53 - 97 µmol/L",
            critical_alert: Some("> 4.0 mg/dL (in acute setting)"),
            clinical_notes: "Primary marker for acute kidney injury (KDIGO criteria: increase ≥0.3 mg/dL within 48h or ≥1.5x baseline).",
        },
        LabReferenceStatic {
            name: "Serum Glucose",
            panel: "BMP",
            conventional_range: "Fasting: 70 - 99 mg/dL | Random: < 140 mg/dL",
            si_range: "Fasting: 3.9 - 5.5 mmol/L",
            critical_alert: Some("< 54 mg/dL (severe neuroglycopenia) or > 400 mg/dL (DKA / HHS risk)"),
            clinical_notes: "Hypoglycemia management: Rule of 15 (15g fast-acting carbohydrate, recheck in 15 mins) or IV D50.",
        },

        // Cardiac
        LabReferenceStatic {
            name: "Troponin I (High-Sensitivity)",
            panel: "Cardiac",
            conventional_range: "Male: < 34 ng/L | Female: < 16 ng/L",
            si_range: "Male: < 34 ng/L | Female: < 16 ng/L",
            critical_alert: Some("Dynamic rise or fall > 99th percentile upper reference limit"),
            clinical_notes: "Hallmark of myocardial necrosis. Serial delta testing at 0h, 1-3h to differentiate acute MI from chronic myocardial injury.",
        },
        LabReferenceStatic {
            name: "B-Type Natriuretic Peptide (BNP)",
            panel: "Cardiac",
            conventional_range: "< 100 pg/mL (NT-proBNP: < 300 pg/mL)",
            si_range: "< 100 ng/L",
            critical_alert: Some("> 400 pg/mL strongly supports acute heart failure decompensation"),
            clinical_notes: "High negative predictive value for ruling out cardiogenic dyspnea. Elevated in renal failure, AFib, older age.",
        },

        // Coagulation
        LabReferenceStatic {
            name: "INR / Prothrombin Time",
            panel: "Coagulation",
            conventional_range: "Normal INR: 0.8 - 1.1 | Therapeutic Warfarin: 2.0 - 3.0 (Mechanical mitral: 2.5 - 3.5)",
            si_range: "0.8 - 1.1",
            critical_alert: Some("> 4.5 (high bleed risk; withhold warfarin), > 9.0 (oral vitamin K indicated)"),
            clinical_notes: "Monitors extrinsic coagulation pathway and warfarin efficacy.",
        },
        LabReferenceStatic {
            name: "Lactate",
            panel: "Critical Care",
            conventional_range: "0.5 - 2.0 mmol/L",
            si_range: "0.5 - 2.0 mmol/L",
            critical_alert: Some("> 4.0 mmol/L (septic shock, severe tissue hypoperfusion)"),
            clinical_notes: "Marker of cellular hypoxia and anaerobic glycolysis. Key metric in sepsis resuscitation bundles.",
        },
    ]
}

pub struct LabReferenceStatic {
    pub name: &'static str,
    pub panel: &'static str,
    pub conventional_range: &'static str,
    pub si_range: &'static str,
    pub critical_alert: Option<&'static str>,
    pub clinical_notes: &'static str,
}

/// Search lab reference ranges by test name or panel.
pub fn search_lab_references(query: &str) -> Vec<LabReference> {
    let lower = query.trim().to_lowercase();
    get_lab_references()
        .iter()
        .filter(|r| {
            lower.is_empty()
                || r.name.to_lowercase().contains(&lower)
                || r.panel.to_lowercase().contains(&lower)
                || r.clinical_notes.to_lowercase().contains(&lower)
        })
        .map(|r| LabReference {
            name: r.name.to_string(),
            panel: r.panel.to_string(),
            conventional_range: r.conventional_range.to_string(),
            si_range: r.si_range.to_string(),
            critical_alert: r.critical_alert.map(str::to_string),
            clinical_notes: r.clinical_notes.to_string(),
        })
        .collect()
}

/// Look up a medical abbreviation.
pub fn lookup_medical_abbreviation(abbr: &str) -> Option<&'static str> {
    let upper = abbr.trim().to_uppercase();
    let clean = upper.trim_matches(|c: char| !c.is_alphanumeric());

    match clean {
        // Frequency & Administration
        "PRN" => Some("Pro Re Nata — as needed"),
        "NPO" => Some("Nil Per Os — nothing by mouth"),
        "BID" => Some("Bis In Die — twice daily"),
        "TID" => Some("Ter In Die — three times daily"),
        "QID" => Some("Quater In Die — four times daily"),
        "QHS" => Some("Quaque Hora Somni — every night at bedtime"),
        "Q4H" => Some("Every 4 hours"),
        "Q6H" => Some("Every 6 hours"),
        "Q8H" => Some("Every 8 hours"),
        "STAT" => Some("Statim — immediately / emergency priority"),
        "AC" => Some("Ante Cibum — before meals"),
        "PC" => Some("Post Cibum — after meals"),
        "PO" => Some("Per Os — orally / by mouth"),
        "IV" => Some("Intravenous"),
        "IM" => Some("Intramuscular"),
        "SC" | "SQ" | "SUBQ" => Some("Subcutaneous"),
        "SL" => Some("Sublingual — under the tongue"),

        // Cardiology & Vitals
        "HTN" => Some("Hypertension (high blood pressure)"),
        "CAD" => Some("Coronary Artery Disease"),
        "CHF" => Some("Congestive Heart Failure"),
        "HFREF" => Some("Heart Failure with Reduced Ejection Fraction (≤40%)"),
        "HFPEF" => Some("Heart Failure with Preserved Ejection Fraction (≥50%)"),
        "AFIB" | "AF" => Some("Atrial Fibrillation"),
        "STEMI" => Some("ST-Elevation Myocardial Infarction"),
        "NSTEMI" => Some("Non-ST-Elevation Myocardial Infarction"),
        "CABG" => Some("Coronary Artery Bypass Graft"),
        "PCI" => Some("Percutaneous Coronary Intervention"),
        "DVT" => Some("Deep Vein Thrombosis"),
        "PE" => Some("Pulmonary Embolism"),
        "MAP" => Some("Mean Arterial Pressure [(2*DBP + SBP) / 3]"),
        "BP" => Some("Blood Pressure"),
        "HR" => Some("Heart Rate"),
        "RR" => Some("Respiratory Rate"),

        // Pulmonary
        "COPD" => Some("Chronic Obstructive Pulmonary Disease"),
        "OSA" => Some("Obstructive Sleep Apnea"),
        "ARDS" => Some("Acute Respiratory Distress Syndrome"),
        "SOB" => Some("Shortness of Breath / Dyspnea"),
        "CXR" => Some("Chest X-Ray"),

        // Nephrology & Endocrine
        "CKD" => Some("Chronic Kidney Disease"),
        "ESRD" => Some("End-Stage Renal Disease (requiring dialysis or transplant)"),
        "AKI" => Some("Acute Kidney Injury"),
        "CRCL" => Some("Creatinine Clearance"),
        "GFR" | "EGFR" => Some("Estimated Glomerular Filtration Rate"),
        "DM" | "T2DM" => Some("Type 2 Diabetes Mellitus"),
        "T1DM" => Some("Type 1 Diabetes Mellitus"),
        "DKA" => Some("Diabetic Ketoacidosis"),
        "HHS" => Some("Hyperosmolar Hyperglycemic State"),
        "HBA1C" | "A1C" => Some("Hemoglobin A1c (glycated hemoglobin, 3-month glycemic control)"),

        // Neurology
        "CVA" => Some("Cerebrovascular Accident (Stroke)"),
        "TIA" => Some("Transient Ischemic Attack"),
        "GCS" => Some("Glasgow Coma Scale (Eye 4, Verbal 5, Motor 6; min 3, max 15)"),
        "AMS" => Some("Altered Mental Status"),
        "LOC" => Some("Loss of Consciousness"),

        // Gastroenterology & General
        "GERD" => Some("Gastroesophageal Reflux Disease"),
        "GI" => Some("Gastrointestinal"),
        "IBD" => Some("Inflammatory Bowel Disease (Crohn's disease / Ulcerative colitis)"),
        "SIRS" => Some("Systemic Inflammatory Response Syndrome"),
        "ED" | "ER" => Some("Emergency Department / Emergency Room"),
        "ICU" => Some("Intensive Care Unit"),
        "PACU" => Some("Post-Anesthesia Care Unit"),
        "OR" => Some("Operating Room"),
        "SBAR" => Some("Situation, Background, Assessment, Recommendation"),
        "SOAP" => Some("Subjective, Objective, Assessment, Plan"),

        _ => None,
    }
}

/// Check a medication list for high-risk contraindicated or severe drug interactions.
pub fn check_drug_interactions(medications: &[&str]) -> Vec<DrugInteractionAlert> {
    let mut alerts = Vec::new();
    let meds_clean: Vec<String> = medications
        .iter()
        .map(|m| m.trim().to_lowercase())
        .collect();

    // Interaction rule definitions
    let rules = [
        (
            vec!["warfarin", "coumadin"],
            vec!["ibuprofen", "naproxen", "ketorolac", "meloxicam", "aspirin", "celecoxib", "nsaid"],
            "Major",
            "Additive antiplatelet effect and direct gastric mucosal injury",
            "Significantly increased risk of severe gastrointestinal hemorrhage and bleeding events",
            "Avoid concomitant use where possible; if mandatory, add PPI gastroprotection and monitor INR closely",
        ),
        (
            vec!["lisinopril", "enalapril", "ramipril", "losartan", "valsartan", "acei", "arb"],
            vec!["spironolactone", "eplerenone", "triamterene", "potassium"],
            "Major",
            "Synergistic inhibition of aldosterone leading to potassium retention",
            "Severe life-threatening hyperkalemia, cardiac arrhythmias",
            "Monitor serum potassium and creatinine within 1-2 weeks of initiation or dose changes",
        ),
        (
            vec!["sertraline", "fluoxetine", "paroxetine", "citalopram", "escitalopram", "ssri", "venlafaxine", "snri"],
            vec!["phenelzine", "tranylcypromine", "selegiline", "maoi", "linezolid", "methylene blue"],
            "Contraindicated",
            "Severe serotonin reuptake inhibition plus breakdown blockade",
            "Serotonin Syndrome (hyperthermia, clonus, autonomic instability, death)",
            "Absolute contraindication. Require at least 14 days washout (5 weeks for fluoxetine)",
        ),
        (
            vec!["sildenafil", "tadalafil", "vardenafil", "viagra", "cialis"],
            vec!["nitroglycerin", "isosorbide", "nitrate", "nitroprusside"],
            "Contraindicated",
            "Synergistic cGMP accumulation causing profound systemic vasodilation",
            "Severe refractory hypotension, myocardial infarction, and cardiovascular collapse",
            "Absolute contraindication. Withhold nitrates for 24h after sildenafil, 48h after tadalafil",
        ),
        (
            vec!["oxycodone", "morphine", "fentanyl", "hydrocodone", "hydromorphone", "methadone", "opioid"],
            vec!["alprazolam", "lorazepam", "diazepam", "clonazepam", "benzodiazepine"],
            "Major",
            "Combined central nervous system and respiratory depression",
            "Profound sedation, respiratory depression, coma, fatal overdose (FDA Black Box Warning)",
            "Avoid co-prescribing; if required, use lowest doses, shortest duration, and co-prescribe naloxone",
        ),
        (
            vec!["metformin", "glucophage"],
            vec!["iodinated contrast", "iv contrast", "ct contrast"],
            "Major",
            "Contrast-induced nephropathy leading to metformin accumulation",
            "Lactic acidosis (high mortality risk)",
            "Discontinue metformin at the time of or prior to iodinated contrast procedure; withhold for 48h and resume only after renal function is re-evaluated",
        ),
        (
            vec!["clopidogrel", "plavix"],
            vec!["omeprazole", "esomeprazole"],
            "Moderate",
            "CYP2C19 competitive inhibition reduces bioactivation of clopidogrel prodrug",
            "Reduced antiplatelet efficacy and increased risk of recurrent ischemic cardiovascular events",
            "Consider pantoprazole or famotidine instead of omeprazole",
        ),
    ];

    for i in 0..meds_clean.len() {
        for j in (i + 1)..meds_clean.len() {
            let med_a = &meds_clean[i];
            let med_b = &meds_clean[j];

            for rule in &rules {
                let matches_a_first = rule.0.iter().any(|needle| med_a.contains(needle))
                    && rule.1.iter().any(|needle| med_b.contains(needle));
                let matches_b_first = rule.1.iter().any(|needle| med_a.contains(needle))
                    && rule.0.iter().any(|needle| med_b.contains(needle));

                if matches_a_first || matches_b_first {
                    alerts.push(DrugInteractionAlert {
                        drug_a: med_a.clone(),
                        drug_b: med_b.clone(),
                        severity: rule.2.to_string(),
                        mechanism: rule.3.to_string(),
                        clinical_effect: rule.4.to_string(),
                        management: rule.5.to_string(),
                    });
                }
            }
        }
    }

    alerts
}

/// Validate a clinical SOAP note for structure and essential sections.
pub fn validate_soap_note(note_text: &str) -> SoapValidationResult {
    let lower = note_text.to_lowercase();

    let has_subjective = lower.contains("subjective")
        || lower.contains("chief complaint")
        || lower.contains("history of present illness")
        || lower.contains("hpi:");

    let has_objective = lower.contains("objective")
        || lower.contains("physical exam")
        || lower.contains("vital signs")
        || lower.contains("vitals:");

    let has_assessment = lower.contains("assessment")
        || lower.contains("impression")
        || lower.contains("differential diagnosis")
        || lower.contains("ddx:");

    let has_plan = lower.contains("plan")
        || lower.contains("recommendations")
        || lower.contains("management:");

    let mut detected_vitals = Vec::new();
    if lower.contains("bp:") || lower.contains("blood pressure") {
        detected_vitals.push("Blood Pressure".to_string());
    }
    if lower.contains("hr:") || lower.contains("heart rate") || lower.contains("pulse:") {
        detected_vitals.push("Heart Rate".to_string());
    }
    if lower.contains("rr:") || lower.contains("respiratory rate") {
        detected_vitals.push("Respiratory Rate".to_string());
    }
    if lower.contains("spo2") || lower.contains("o2 sat") {
        detected_vitals.push("Oxygen Saturation".to_string());
    }
    if lower.contains("temp:") || lower.contains("temperature") {
        detected_vitals.push("Temperature".to_string());
    }

    let mut score = 0;
    if has_subjective { score += 25; }
    if has_objective { score += 25; }
    if has_assessment { score += 25; }
    if has_plan { score += 25; }

    let mut recommendations = Vec::new();
    if !has_subjective {
        recommendations.push("Missing Subjective section: Include Chief Complaint (CC) and History of Present Illness (HPI).".to_string());
    }
    if !has_objective {
        recommendations.push("Missing Objective section: Document Vital Signs, Physical Exam findings, and Diagnostic Lab/Imaging results.".to_string());
    } else if detected_vitals.len() < 3 {
        recommendations.push("Objective section contains incomplete vital signs: Include BP, HR, RR, SpO2, and Temp.".to_string());
    }
    if !has_assessment {
        recommendations.push("Missing Assessment section: Formulate a prioritized Differential Diagnosis and clinical rationale.".to_string());
    }
    if !has_plan {
        recommendations.push("Missing Plan section: Specify diagnostic tests ordered, medication interventions, patient education, and follow-up timeline.".to_string());
    }

    SoapValidationResult {
        has_subjective,
        has_objective,
        has_assessment,
        has_plan,
        detected_vitals,
        score_pct: score,
        recommendations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_up_lab_references() {
        let results = search_lab_references("potassium");
        assert!(!results.is_empty());
        assert!(results[0].conventional_range.contains("3.5 - 5.0"));
        assert!(results[0].critical_alert.is_some());
    }

    #[test]
    fn looks_up_medical_abbreviations() {
        assert_eq!(
            lookup_medical_abbreviation("NPO"),
            Some("Nil Per Os — nothing by mouth")
        );
        assert_eq!(
            lookup_medical_abbreviation("PRN"),
            Some("Pro Re Nata — as needed")
        );
        assert_eq!(
            lookup_medical_abbreviation("STEMI"),
            Some("ST-Elevation Myocardial Infarction")
        );
    }

    #[test]
    fn detects_drug_interactions() {
        let meds = ["Warfarin 5mg daily", "Ibuprofen 400mg PRN"];
        let alerts = check_drug_interactions(&meds);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, "Major");
        assert!(alerts[0].clinical_effect.contains("gastrointestinal hemorrhage"));

        let safe_meds = ["Acetaminophen 500mg", "Amoxicillin 500mg"];
        assert!(check_drug_interactions(&safe_meds).is_empty());
    }

    #[test]
    fn validates_soap_notes() {
        let note = r#"
        Subjective: 45 yo male presents with 2 days of productive cough and fever.
        Objective: BP: 120/80, HR: 88, Temp: 101.4F, SpO2: 97% on room air. Crackles in right lower lung field.
        Assessment: Community-acquired pneumonia (CAP).
        Plan: Prescribe Azithromycin 500mg day 1 then 250mg days 2-5. Encourage hydration. Return if SOB worsens.
        "#;
        let res = validate_soap_note(note);
        assert_eq!(res.score_pct, 100);
        assert!(res.has_subjective);
        assert!(res.has_objective);
        assert!(res.has_assessment);
        assert!(res.has_plan);
        assert!(res.detected_vitals.len() >= 3);
        assert!(res.recommendations.is_empty());
    }
}
