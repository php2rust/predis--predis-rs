//! Port of Predis' cluster connections: [`RedisCluster`], whose slots the
//! servers know, and [`PredisCluster`], which shards the keys itself.
//!
//! Upstream: none

mod predis_cluster;
mod redis_cluster;

pub use self::predis_cluster::{PredisCluster, RingNode};
pub use self::redis_cluster::RedisCluster;
