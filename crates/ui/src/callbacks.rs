use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, Window};

pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;
pub type Callback1<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
pub type Callback2<T, U> = Rc<dyn Fn(T, U, &mut Window, &mut App)>;
pub type Callback3<T, U, V> = Rc<dyn Fn(T, U, V, &mut Window, &mut App)>;
pub type RefCallback<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;
pub type RefCallback2<T, U> = Rc<dyn Fn(T, &U, &mut Window, &mut App)>;

pub type AppCallback = Rc<dyn Fn(&mut App)>;
pub type AppCallback1<T> = Rc<dyn Fn(T, &mut App)>;

pub type BoxCallback = Box<dyn Fn(&mut Window, &mut App) + 'static>;
pub type BoxCallback1<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;
pub type BoxRefCallback<T> = Box<dyn Fn(&T, &mut Window, &mut App) + 'static>;
pub type BoxRefCallback2<T, U> = Box<dyn Fn(T, &U, &mut Window, &mut App) + 'static>;

pub type CallbackSlot = Rc<RefCell<Option<Callback>>>;
pub type CallbackSlot1<T> = Rc<RefCell<Option<Callback1<T>>>>;
pub type CallbackSlot2<T, U> = Rc<RefCell<Option<Callback2<T, U>>>>;
