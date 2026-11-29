//! Herstellerneutraler KNX-Kern.
//!
//! Der Kern arbeitet ausschliesslich mit dem, was KNX fuer alle Hersteller gleich festlegt:
//! dem Katalogschema (`.knxprod`) und den Stammdaten der KNX Association (`knx_master.xml`).
//! Er enthaelt kein Wissen ueber einzelne Geraete oder Hersteller.

pub mod app;
pub mod archive;
pub mod build;
pub mod codec;
pub mod diag;
pub mod download;
pub mod edit;
pub mod ets;
pub mod eval;
pub mod hardware;
pub mod image;
pub mod library;
pub mod load;
pub mod master;
pub mod model;
pub mod names;
pub mod project;
pub mod tables;
pub mod view;
pub mod xml;
