//! Rules of the Spector engine, independent of any user interface.
//!
//! [`load`] reads a game folder into a [`Game`], and a [`Session`] plays it:
//! it takes what the player types and returns what to show.
//!
//! [`Project`] creates and changes the files of a game folder.

mod author;
mod condition;
mod display;
mod game;
mod loader;
mod messages;
mod rules;
mod saves;
mod session;
mod vocabulary;

pub use author::{Carry, Changes, EditError, FactUse, Project, Reply, create_game};
pub use condition::{Condition, Facts, Value};
pub use display::{Blocks, Display, DisplayChanges, Palette};
pub use game::{
    Action, Direction, Exit, Game, InputModes, Object, Scene, SceneObjects, Settings, Text,
};
pub use loader::{Loaded, Problem, load};
pub use messages::Messages;
pub use session::{Choice, Output, Session, State};
