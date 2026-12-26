// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

// Library functions with loops.
library Series {
    function sum(uint256 n) internal pure returns (uint256 total) {
        for (uint256 i = 1; i <= n; i++) total += i;
    }

    function product(uint256 n) internal pure returns (uint256 total) {
        total = 1;
        while (n > 1) total *= n--;
    }
}
