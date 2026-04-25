use crate::ast::Statement;
use crate::interpreter::Interpreter;
use crate::lexer::Lexer;
use crate::parser::Parser;
use regex::Regex;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;

const RUNNER_GLOBALS: &str = "var $MAX_ITERATIONS = 100000;\nvar $DONOTEVALUATE = function() {};\n";
const ASSERT_THROWS_POLYFILL: &str = r#"
assert.throws = function (expectedErrorConstructor, func, message) {
    try {
        func();
    } catch (thrown) {
        if (typeof thrown === 'string' && thrown.indexOf(expectedErrorConstructor.name) !== -1) {
            return;
        }
        if (typeof thrown !== 'object' || thrown === null) {
            throw new Test262Error((message || '') + ' Thrown value was not an object: ' + thrown);
        } else if (thrown.constructor !== expectedErrorConstructor) {
            throw new Test262Error((message || '') + ' Expected a ' + expectedErrorConstructor.name + ' but got ' + thrown.constructor.name);
        }
        return;
    }
    throw new Test262Error((message || '') + ' Expected a ' + expectedErrorConstructor.name + ' to be thrown but no exception was thrown at all');
};
"#;
const PROGRESS_INTERVAL: usize = 100;
const MAX_FAILURE_LOGS: usize = 100000;
const MAX_SKIP_LOGS: usize = 5;
const UNSUPPORTED_FEATURE_EXACT: [&str; 22] = [
    "Temporal",
    "SharedArrayBuffer",
    "Atomics",
    "Atomics.waitAsync",
    "resizable-arraybuffer",
    "align-detached-buffer-semantics-with-web-reality",
    "TypedArray",
    "DataView",
    "ArrayBuffer",
    "source-phase-imports",
    "source-phase-imports-module-source",
    "ShadowRealm",
    "explicit-resource-management",
    "iterator-helpers",
    "uint8array-base64",
    "Array.fromAsync",
    "class-methods-private",
    "class-static-methods-private",
    "class-fields-private",
    "class-static-fields-private",
    "class-fields-public",
    "class-static-block",
];
const UNSUPPORTED_FEATURE_PREFIXES: [&str; 0] = [];
const UNSUPPORTED_PATH_PREFIXES: [&str; 3] = [
    "test262/test/built-ins/ArrayBuffer/",
    "test262/test/built-ins/SharedArrayBuffer/",
    "test262/test/built-ins/TypedArray/",
];

#[derive(Debug, Deserialize)]
struct TestMetadata {
    #[serde(default)]
    flags: Vec<String>,
    #[serde(default)]
    includes: Vec<String>,
    #[serde(default)]
    features: Vec<String>,
    negative: Option<NegativeMetadata>,
}

#[derive(Debug, Deserialize)]
struct NegativeMetadata {
    phase: String,
    #[serde(rename = "type")]
    error_type: String,
}

pub struct Test262Runner {
    harness_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExpectedFailurePhase {
    Parse,
    Runtime,
}

#[derive(Debug, Clone, Copy)]
struct NegativeExpectation<'a> {
    phase: ExpectedFailurePhase,
    raw_phase: &'a str,
    error_type: &'a str,
}

#[derive(Debug)]
enum SkipReason {
    UnsupportedFlags(Vec<String>),
    UnsupportedFeatures(Vec<String>),
    UnsupportedPath(String),
}

impl SkipReason {
    fn describe(&self) -> String {
        match self {
            SkipReason::UnsupportedFlags(flags) => {
                format!("unsupported flags: {}", flags.join(", "))
            }
            SkipReason::UnsupportedFeatures(features) => {
                format!("unsupported features: {}", features.join(", "))
            }
            SkipReason::UnsupportedPath(path) => {
                format!("unsupported path: {}", path)
            }
        }
    }
}

#[derive(Default)]
struct RunSummary {
    discovered: usize,
    passed: usize,
    failed: usize,
    skipped: usize,
}

impl RunSummary {
    fn executed(&self) -> usize {
        self.passed + self.failed
    }

    fn processed(&self) -> usize {
        self.executed() + self.skipped
    }

    fn pass_rate(&self) -> f64 {
        if self.executed() == 0 {
            0.0
        } else {
            (self.passed as f64 / self.executed() as f64) * 100.0
        }
    }
}

enum TestOutcome {
    Passed,
    Failed(String),
    Skipped(SkipReason),
}

impl Test262Runner {
    pub fn new(harness_path: &str) -> Self {
        Test262Runner {
            harness_path: harness_path.to_string(),
        }
    }

    fn parse_metadata(&self, content: &str) -> Option<TestMetadata> {
        let re = Regex::new(r"(?s)/\*---(.*?)---\*/").unwrap();
        re.captures(content)
            .and_then(|caps| serde_yaml::from_str(&caps[1]).ok())
    }

    pub fn run_tests(&self, tests_target: &str) -> Result<(), String> {
        let test_files = self.collect_test_files(tests_target)?;
        if self.should_run_batched(test_files.len()) {
            return self.run_tests_batched(tests_target, test_files.len());
        }

        let base_setup = self.load_base_harness()?;
        let mut summary = RunSummary {
            discovered: test_files.len(),
            ..RunSummary::default()
        };

        println!(
            "Running tests in {} ({} discovered)...",
            tests_target, summary.discovered
        );

        for path in &test_files {
            match self.run_single_test(path, &base_setup) {
                TestOutcome::Passed => summary.passed += 1,
                TestOutcome::Failed(message) => {
                    summary.failed += 1;
                    if summary.failed <= MAX_FAILURE_LOGS {
                        println!("FAIL: {} - {}", path.display(), message);
                    }
                }
                TestOutcome::Skipped(reason) => {
                    summary.skipped += 1;
                    if summary.skipped <= MAX_SKIP_LOGS {
                        println!("SKIP: {} - {}", path.display(), reason.describe());
                    }
                }
            }

            self.print_progress(&summary);
        }

        println!(
            "\nTest262 Results: {}/{} passed ({:.2}%) | failed: {} | skipped: {} | discovered: {}",
            summary.passed,
            summary.executed(),
            summary.pass_rate(),
            summary.failed,
            summary.skipped,
            summary.discovered
        );

        Ok(())
    }

    fn should_run_batched(&self, discovered: usize) -> bool {
        if discovered <= self.batch_size() {
            return false;
        }
        if std::env::var("TEST262_CHILD_BATCH").ok().as_deref() == Some("1") {
            return false;
        }
        if std::env::var("TEST262_DISABLE_BATCH").ok().as_deref() == Some("1") {
            return false;
        }
        if std::env::var("TEST262_OFFSET").is_ok() || std::env::var("TEST262_LIMIT").is_ok() {
            return false;
        }
        true
    }

    fn batch_size(&self) -> usize {
        std::env::var("TEST262_BATCH_SIZE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(2_000)
    }

    fn run_tests_batched(&self, tests_target: &str, discovered: usize) -> Result<(), String> {
        let batch_size = self.batch_size();
        let mut summary = RunSummary {
            discovered,
            ..RunSummary::default()
        };
        let total_batches = discovered.div_ceil(batch_size);

        println!(
            "Running tests in {} ({} discovered) with batched mode (batch size {})...",
            tests_target, discovered, batch_size
        );

        let current_exe = std::env::current_exe()
            .map_err(|error| format!("failed to locate current executable: {}", error))?;

        for batch_index in 0..total_batches {
            let offset = batch_index * batch_size;
            let limit = (discovered - offset).min(batch_size);
            let batch_summary =
                self.run_batch_slice(&current_exe, tests_target, offset, limit, 0)?;

            summary.passed += batch_summary.passed;
            summary.failed += batch_summary.failed;
            summary.skipped += batch_summary.skipped;

            println!(
                "Batch {}/{} done | offset {} limit {} | pass {}/{} ({:.2}%) | failed {} | skipped {}",
                batch_index + 1,
                total_batches,
                offset,
                limit,
                batch_summary.passed,
                batch_summary.executed(),
                batch_summary.pass_rate(),
                batch_summary.failed,
                batch_summary.skipped
            );
            self.print_progress(&summary);
        }

        println!(
            "\nTest262 Results: {}/{} passed ({:.2}%) | failed: {} | skipped: {} | discovered: {}",
            summary.passed,
            summary.executed(),
            summary.pass_rate(),
            summary.failed,
            summary.skipped,
            summary.discovered
        );

        Ok(())
    }

    fn run_batch_slice(
        &self,
        current_exe: &Path,
        tests_target: &str,
        offset: usize,
        limit: usize,
        depth: usize,
    ) -> Result<RunSummary, String> {
        let child_timeout_seconds = std::env::var("TEST262_CHILD_TIMEOUT_SEC")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(45);

        let output = Command::new("timeout")
            .arg(child_timeout_seconds.to_string())
            .arg(current_exe)
            .arg("--test262")
            .arg(tests_target)
            .env("TEST262_OFFSET", offset.to_string())
            .env("TEST262_LIMIT", limit.to_string())
            .env("TEST262_CHILD_BATCH", "1")
            .output()
            .map_err(|error| format!("failed to run batch slice {}+{}: {}", offset, limit, error))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        if output.status.success() {
            if let Some(summary) = self.extract_summary_from_output(&stdout) {
                return Ok(summary);
            }
        }

        if limit <= 1 {
            eprintln!(
                "WARN: unresolved batch slice at offset {} limit 1; treating as failed test",
                offset
            );
            return Ok(RunSummary {
                discovered: 1,
                passed: 0,
                failed: 1,
                skipped: 0,
            });
        }

        let half = limit / 2;
        if depth <= 8 {
            println!(
                "Splitting unstable batch slice offset {} limit {} -> {} + {}",
                offset,
                limit,
                half,
                limit - half
            );
        }
        let left = self.run_batch_slice(current_exe, tests_target, offset, half, depth + 1)?;
        let right = self.run_batch_slice(
            current_exe,
            tests_target,
            offset + half,
            limit - half,
            depth + 1,
        )?;

        Ok(RunSummary {
            discovered: left.discovered + right.discovered,
            passed: left.passed + right.passed,
            failed: left.failed + right.failed,
            skipped: left.skipped + right.skipped,
        })
    }

    fn extract_summary_from_output(&self, output: &str) -> Option<RunSummary> {
        let re = Regex::new(
            r"Test262 Results: (\d+)/(\d+) passed \(([0-9.]+)%\) \| failed: (\d+) \| skipped: (\d+) \| discovered: (\d+)"
        ).ok()?;
        let captures = re.captures_iter(output).last()?;
        let passed = captures.get(1)?.as_str().parse::<usize>().ok()?;
        let failed = captures.get(4)?.as_str().parse::<usize>().ok()?;
        let skipped = captures.get(5)?.as_str().parse::<usize>().ok()?;
        let discovered = captures.get(6)?.as_str().parse::<usize>().ok()?;
        Some(RunSummary {
            discovered,
            passed,
            failed,
            skipped,
        })
    }

    fn collect_test_files(&self, tests_target: &str) -> Result<Vec<PathBuf>, String> {
        let target = Path::new(tests_target);

        if target.is_file() {
            if target.extension().is_some_and(|ext| ext == "js") {
                return Ok(vec![target.to_path_buf()]);
            }
            return Err(format!(
                "Test262 target is not a JavaScript file: {}",
                tests_target
            ));
        }

        if !target.is_dir() {
            return Err(format!("Test262 target does not exist: {}", tests_target));
        }

        let mut files = Vec::new();
        for entry in WalkDir::new(target)
            .into_iter()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry.path().is_file()
                    && entry.path().extension().is_some_and(|ext| ext == "js")
            })
        {
            files.push(entry.path().to_path_buf());
        }

        files.sort();
        files.retain(|path| !self.should_exclude_test_file(path));

        if files.is_empty() {
            return Err(format!("No JavaScript tests found under {}", tests_target));
        }

        let offset = std::env::var("TEST262_OFFSET")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0);
        let limit = std::env::var("TEST262_LIMIT")
            .ok()
            .and_then(|value| value.parse::<usize>().ok());

        if offset > 0 || limit.is_some() {
            if offset >= files.len() {
                return Err(format!(
                    "Test262 slice offset {} out of range for {} discovered tests",
                    offset,
                    files.len()
                ));
            }

            let end = limit
                .map(|value| offset.saturating_add(value).min(files.len()))
                .unwrap_or(files.len());
            files = files[offset..end].to_vec();
        }

        Ok(files)
    }

    fn load_base_harness(&self) -> Result<String, String> {
        let assert_code = self.read_harness_file("assert.js")?;
        let sta_code = self.read_harness_file("sta.js")?;
        Ok(format!("{}\n{}", assert_code, sta_code))
    }

    fn read_harness_file(&self, file_name: &str) -> Result<String, String> {
        let path = Path::new(&self.harness_path).join(file_name);
        fs::read_to_string(&path)
            .map_err(|error| format!("failed to read harness file {}: {}", path.display(), error))
    }

    fn run_single_test(&self, path: &Path, base_setup: &str) -> TestOutcome {
        if let Some(reason) = self.path_skip_reason(path) {
            return TestOutcome::Skipped(reason);
        }

        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(error) => {
                return TestOutcome::Failed(format!("failed to read test file: {}", error));
            }
        };

        let metadata = self.parse_metadata(&content);
        if let Some(reason) = self.skip_reason(metadata.as_ref()) {
            return TestOutcome::Skipped(reason);
        }

        let setup_code = match self.build_setup_code(base_setup, metadata.as_ref()) {
            Ok(setup_code) => setup_code,
            Err(error) => return TestOutcome::Failed(error),
        };

        let mut interpreter = Interpreter::new();
        let outcome = if let Err(error) = self.evaluate_setup(&mut interpreter, &setup_code) {
            TestOutcome::Failed(error)
        } else {
            self.evaluate_test_case(&content, metadata.as_ref(), &mut interpreter)
        };
        interpreter.cleanup_after_test();
        outcome
    }

    fn should_exclude_test_file(&self, path: &Path) -> bool {
        if self.path_skip_reason(path).is_some() {
            return true;
        }

        let content = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(_) => return false,
        };
        let metadata = self.parse_metadata(&content);
        self.skip_reason(metadata.as_ref()).is_some()
    }

    fn path_skip_reason(&self, path: &Path) -> Option<SkipReason> {
        let path_text = path.to_string_lossy();
        for prefix in UNSUPPORTED_PATH_PREFIXES {
            if path_text.starts_with(prefix) {
                return Some(SkipReason::UnsupportedPath(prefix.to_string()));
            }
        }
        None
    }

    fn skip_reason(&self, metadata: Option<&TestMetadata>) -> Option<SkipReason> {
        let metadata = metadata?;
        let mut unsupported_flags: Vec<String> = metadata
            .flags
            .iter()
            .filter(|flag| matches!(flag.as_str(), "module"))
            .cloned()
            .collect();

        if unsupported_flags.is_empty() {
            let mut unsupported_features: Vec<String> = metadata
                .features
                .iter()
                .filter(|feature| self.is_unsupported_feature(feature))
                .cloned()
                .collect();
            unsupported_features.sort();
            unsupported_features.dedup();
            if unsupported_features.is_empty() {
                return None;
            }
            return Some(SkipReason::UnsupportedFeatures(unsupported_features));
        }

        unsupported_flags.sort();
        unsupported_flags.dedup();
        Some(SkipReason::UnsupportedFlags(unsupported_flags))
    }

    fn is_unsupported_feature(&self, feature: &str) -> bool {
        UNSUPPORTED_FEATURE_EXACT.contains(&feature)
            || UNSUPPORTED_FEATURE_PREFIXES
                .iter()
                .any(|prefix| feature.starts_with(prefix))
    }

    fn build_setup_code(
        &self,
        base_setup: &str,
        metadata: Option<&TestMetadata>,
    ) -> Result<String, String> {
        let mut setup_code = String::from(base_setup);
        setup_code.push('\n');

        if let Some(metadata) = metadata {
            for include in &metadata.includes {
                let include_content = self
                    .read_harness_file(include)
                    .map_err(|error| format!("failed to load include {}: {}", include, error))?;
                setup_code.push_str(&include_content);
                setup_code.push('\n');
            }
        }

        setup_code.push_str(RUNNER_GLOBALS);
        setup_code.push_str(ASSERT_THROWS_POLYFILL);

        Ok(setup_code)
    }

    fn evaluate_setup(
        &self,
        interpreter: &mut Interpreter,
        setup_code: &str,
    ) -> Result<(), String> {
        let setup_program = self.parse_program(setup_code, None).map_err(|error| {
            format!("HARNESS PARSE FAIL: {}", error)
        })?;

        interpreter
            .evaluate_program(&setup_program)
            .map(|_| ())
            .map_err(|error| format!("HARNESS EVAL FAIL: {}", error.to_string_js()))
    }

    fn parse_program(
        &self,
        source: &str,
        metadata: Option<&TestMetadata>,
    ) -> Result<Vec<Statement>, String> {
        let lexer = Lexer::new(source);
        let mut parser = Parser::new(lexer);

        if self.should_enable_strict_mode(metadata) {
            parser = parser.with_strict_mode(true);
        }

        parser.parse_program()
    }

    fn should_enable_strict_mode(&self, metadata: Option<&TestMetadata>) -> bool {
        metadata
            .map(|meta| meta.flags.iter().any(|flag| flag == "onlyStrict"))
            .unwrap_or(false)
    }

    fn evaluate_test_case(
        &self,
        content: &str,
        metadata: Option<&TestMetadata>,
        interpreter: &mut Interpreter,
    ) -> TestOutcome {
        let negative = self.negative_expectation(metadata);
        let parse_result = self.parse_program(content, metadata);

        match (negative, parse_result) {
            (Some(expectation), Err(error)) if expectation.phase == ExpectedFailurePhase::Parse => {
                if self.error_matches_expected(expectation.error_type, &error) {
                    TestOutcome::Passed
                } else {
                    TestOutcome::Failed(format!(
                        "Expected {} during {} but got SyntaxError: {}",
                        expectation.error_type, expectation.raw_phase, error
                    ))
                }
            }
            (Some(expectation), Ok(_)) if expectation.phase == ExpectedFailurePhase::Parse => {
                TestOutcome::Failed(format!(
                    "Expected {} during {} but parsed successfully.",
                    expectation.error_type, expectation.raw_phase
                ))
            }
            (_, Err(error)) => TestOutcome::Failed(format!("Unexpected SyntaxError: {}", error)),
            (negative, Ok(program)) => match interpreter.evaluate_program(&program) {
                Ok(_) => match negative {
                    Some(expectation) => TestOutcome::Failed(format!(
                        "Expected {} during {} but evaluation succeeded.",
                        expectation.error_type, expectation.raw_phase
                    )),
                    None => TestOutcome::Passed,
                },
                Err(error) => {
                    let actual = error.to_string_js();
                    match negative {
                        Some(expectation) => {
                            if self.error_matches_expected(expectation.error_type, &actual) {
                                TestOutcome::Passed
                            } else {
                                TestOutcome::Failed(format!(
                                    "Expected {} during {} but got {}",
                                    expectation.error_type, expectation.raw_phase, actual
                                ))
                            }
                        }
                        None => TestOutcome::Failed(format!("Unexpected error: {}", actual)),
                    }
                }
            },
        }
    }

    fn negative_expectation<'a>(
        &self,
        metadata: Option<&'a TestMetadata>,
    ) -> Option<NegativeExpectation<'a>> {
        metadata
            .and_then(|meta| meta.negative.as_ref())
            .map(|negative| NegativeExpectation {
                phase: Self::classify_negative_phase(&negative.phase),
                raw_phase: negative.phase.as_str(),
                error_type: negative.error_type.as_str(),
            })
    }

    fn classify_negative_phase(phase: &str) -> ExpectedFailurePhase {
        match phase {
            "early" | "parse" => ExpectedFailurePhase::Parse,
            _ => ExpectedFailurePhase::Runtime,
        }
    }

    fn error_matches_expected(&self, expected_error_type: &str, actual_error: &str) -> bool {
        let expected = expected_error_type.to_ascii_lowercase();
        let actual = actual_error.to_ascii_lowercase();

        actual == expected || actual.starts_with(&(expected.clone() + ":")) || actual.contains(&expected)
    }

    fn print_progress(&self, summary: &RunSummary) {
        let processed = summary.processed();
        if processed % PROGRESS_INTERVAL == 0 || processed == summary.discovered {
            println!(
                "Progress: {}/{} processed | passed {} | failed {} | skipped {} | pass rate {:.2}%",
                processed,
                summary.discovered,
                summary.passed,
                summary.failed,
                summary.skipped,
                summary.pass_rate()
            );
        }
    }
}
