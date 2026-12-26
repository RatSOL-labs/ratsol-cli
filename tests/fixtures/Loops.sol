// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

import {Series} from "./lib/Series.sol";

// Loops and recursion are outside the supported subset, wherever the contract gets them from.
contract Sums {
    uint256 public total;

    function add(uint8 n) external {
        total = Series.sum(n);
    }
}

contract Halves {
    uint256 public total;

    function set(uint256 n) external {
        total = _log(n);
    }

    function _log(uint256 n) private pure returns (uint256) {
        return n < 2 ? 0 : _log(n / 2) + 1;
    }
}

// Only the constructor has a loop.
contract Starts {
    uint256 public total;

    constructor() {
        for (uint256 i = 0; i < 3; i++) total += 1;
    }
}
