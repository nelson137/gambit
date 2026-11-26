# CLAUDE.md

## Doc comments

Follow these rules when writing or revising doc comments (`///`). Read the existing doc comments
for the writing style.

- Write in imperative present tense: "Return the state's position as a board", not "Returns the
  state's position as a board".
- Start a doc with a brief sentence that says what the item does, or more than one sentence if
  truly necessary. If more explanation is merited, follow it with a paragraph. This applies to
  every doc, not only to functions. It is a strong suggestion, not a requirement.
- Do not leak a layer of abstraction. Describe an item at its own level, and leave an effect
  that is another item's responsibility to that item's doc: "mark the input as invalid", not
  "turn the border red", because the border color is the responsibility of
  `FenTextInputInvalid`.
- Use "given" when talking about arguments, and prefer "when given" over "if given": "or hide
  both when given `None`", not "or hide both for `None`".
- Say what a function does, not when or where to use it.
- The exception is a system that does not run every frame, such as one that runs on state enter.
  Noting when it runs is fine. Its own sentence is often clearer, but is not required: "Reset
  the menu to its defaults. Run when `MenuState::FenInput` is entered."
- Repeating an explanation that also lives elsewhere is fine for a nuanced part of the logic.
  The doc of `FenInputMenuControls::commit_fen` explains which handlers commit the value and why,
  although the "FEN Text Input" section comment covers it too.
- An item in app code that only exists for tests says so explicitly at the start of its doc, when it
  has one: "A count of how many times the FEN text input's value is parsed. Only used in tests." It
  does not need a doc for that alone.
- Refer to a thing by the same name everywhere: in docs, in plain comments, and in assertion
  messages. The input of the FEN input menu is the "FEN text input", never the "FEN input".
- Call what a text input holds its "value", not its "text": "Commit the value of the FEN text
  input", not "Commit the text of the FEN text input". This also applies to the text input inside
  a number input.
- Call what a number input holds its "value" too, not its "number": "Set the value of the given
  number input", not "Set the number of the given number input". This also applies to what a number
  input sends, such as the values of a drag.
- Prefer "produce" over "give" for the result of an operation: "a control edit can produce a
  position that cannot become a board", not "can give a position".
- Wrap docs and plain comments at 100 columns. After changing any word of a paragraph or a list
  item, re-wrap all of it so that every line is filled up to 100 columns.

### Components

- A marker component that acts as a unique ID for an element: say what the marked entity is. Do
  not write "Mark ...".

  ```rust
  /// The root of the FEN input menu.
  struct FenInputMenu;
  ```

- Any other component: say what the component does, in a voice like "When present, indicates
  that ..." or "Cause the ... to update live". Do not describe the situation in which the
  component is present, as in "Mark X while Y". That wording only says that the component and Y
  coincide. It does not say that Y happens only while the component is present, or that the
  component is the cause of Y.

  ```rust
  /// Cause the validity indicators of the FEN text input to update live.
  ///
  /// While the FEN text input container has this component, every edit that changes the value
  /// re-checks its validity, and the border and the load button react. Without it the value is only
  /// checked when it is committed.
  struct FenTextInputLiveValidation;
  ```

- Below the first sentence, say exactly what the component does. If the effect is visual, say so
  in the first sentence and name the visual change below it.

  ```rust
  /// Visually mark the FEN text input as invalid.
  ///
  /// Turn the border of the FEN text input container red when added to it, and transparent when
  /// removed.
  struct FenTextInputInvalid;
  ```

## Code

- A method does the one operation its name says. When two distinct operations happen together at
  every call site, keep them as two calls in each caller. Do not fold one into the other's
  method.
- Name the type of a system set in the plural, even when it holds one system.

## Tests

- Do not add a helper function that only one test uses. Keep the assertions inside the test, as
  a loop over the cases if the same block would otherwise repeat.
- In `assert_eq!`, put the expected value first and the value under test second.
- In a table of test cases, each tuple starts with a label and ends with the closure that applies
  the edit, with the expected values between them. Its doc follows the same order: "Test cases for
  ...", then "Each case holds:" and a numbered list ("A label.", "The expected ... after the
  edit.", "A closure that applies the edit.").
- Do not merge tests because they overlap. Short tests that each show one behaviour are easier
  to read, even when their setup and calls repeat.
- The FEN input menu has two test layers with different rules:
  - The state tests in `src/game/menu/fen_input_menu/state.rs` test the API of the state struct
    only, never from the point of view of the UI. They still cover every method call the menu
    makes, and every combination and ordering of those calls.
  - The menu tests in `src/game/menu/fen_input_menu/tests.rs` pin user flows. A test with a step
    that a user cannot perform does not belong there. If some logic can only be reached that
    way, question whether the logic is needed before pinning it.
  - The menu tests may repeat rules that the state tests cover, with fewer cases.
  - Keep the menu tests in the one file, organized by sub-module. Do not split it into a file per
    sub-module: one file is easier to navigate and to keep organized.

## Working in this repo

- Use the LSP tool (rust-analyzer) where it helps: references, callers, definitions, and hover.
- Treat what the user observes in the running app as ground truth over what the crate sources
  suggest. Do not assert runtime focus or picking behaviour from a grep. Say that it is
  unverified, or test it.
