// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Does not compile: `ratsol verify` reports solc's error.
contract Broken {
    uint256 public total
}
