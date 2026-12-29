// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.39;

import {Owned} from "@helpers/Owned.sol";

// Outside the supported subset, since gas is not modelled.
contract Store is Owned {
    uint256 public price;

    function gasLeft() external view returns (uint256) {
        return gasleft();
    }
}

// Has no specification.
contract Free {
    uint256 public total;
}
