// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

import {Maths} from "@helpers/Maths.sol";

contract Best {
    uint256 public best;

    function offer(uint256 amount) external {
        best = Maths.max(best, amount);
    }
}
